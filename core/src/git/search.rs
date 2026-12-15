use super::browser::{is_link, project_path};
use super::*;
use chrono::{DateTime, Utc};
use notify::{RecommendedWatcher, RecursiveMode, Watcher};
use std::collections::{BTreeMap, BTreeSet};
use std::sync::{Arc, Mutex};
use walkdir::WalkDir;

// A read-only bucket connection owns its own temporary filename index.
// No Git commands, file content reads, or writes to the shared journal.
pub struct SearchIndex {
    file: PathBuf,
    db: Connection,
    watches: BTreeMap<String, ProjectWatch>,
}

struct ProjectWatch {
    watcher: Option<RecommendedWatcher>,
    changes: Arc<Mutex<BTreeSet<PathBuf>>>,
}

impl ProjectWatch {
    fn new(root: &Path) -> Self {
        let changes = Arc::new(Mutex::new(BTreeSet::from([root.to_owned()])));
        let queue = changes.clone();
        let base = root.to_owned();
        let watcher = notify::recommended_watcher(move |event: notify::Result<notify::Event>| {
            let mut changed = queue.lock().unwrap();
            match event {
                Ok(e) if !e.need_rescan() && !e.paths.is_empty() => {
                    if !e.kind.is_access() {
                        for path in e.paths {
                            if path.strip_prefix(&base).is_ok_and(|rel| {
                                !rel.iter().any(|c| c.eq_ignore_ascii_case(".git"))
                            }) {
                                changed.insert(path);
                            }
                        }
                    }
                }
                _ => {
                    changed.insert(base.clone());
                }
            }
        })
        .and_then(|mut w| {
            w.watch(root, RecursiveMode::Recursive)?;
            Ok(w)
        })
        .ok();
        Self { watcher, changes }
    }

    fn update(&self, db: &Connection, root: &str) -> Result<()> {
        let base = Path::new(root);
        let mut changes = std::mem::take(&mut *self.changes.lock().unwrap());
        if self.watcher.is_none() {
            changes.insert(base.to_owned());
        }
        if changes.is_empty() {
            return Ok(());
        }
        let tx = db.unchecked_transaction()?;
        let mut last = None::<PathBuf>;
        for path in changes {
            if last.as_ref().is_some_and(|p| path.starts_with(p)) {
                continue;
            }
            let relative = path
                .strip_prefix(base)?
                .to_string_lossy()
                .replace(std::path::MAIN_SEPARATOR, "/");
            if relative.is_empty() {
                tx.execute("DELETE FROM project_files WHERE root=?", [root])?;
            } else {
                tx.execute(
                    "DELETE FROM project_files WHERE root=?1 AND rel=?2",
                    params![root, relative],
                )?;
                tx.execute(
                    "DELETE FROM project_files WHERE root=?1 AND rel>=?2||'/' AND rel<?2||'0'",
                    params![root, relative],
                )?;
                // A deletion has no new entry. Never traverse a link created since the last scan.
                if project_path(root, &relative).is_err()
                    || path
                        .ancestors()
                        .skip(1)
                        .take_while(|dir| *dir != base)
                        .any(|dir| dir.join(".git").exists())
                {
                    continue;
                }
            }
            index_tree(&tx, root, &path)?;
            last = Some(path);
        }
        tx.commit()?;
        Ok(())
    }
}

fn index_tree(db: &Connection, root: &str, path: &Path) -> Result<()> {
    let mut insert =
        db.prepare_cached("INSERT OR REPLACE INTO project_files VALUES(?,?,?,?,?,?)")?;
    let mut walk = WalkDir::new(path).follow_root_links(false).into_iter();
    while let Some(next) = walk.next() {
        let Ok(item) = next else { continue };
        if item.path() == Path::new(root) {
            continue;
        }
        let Ok(meta) = item.metadata() else {
            if item.file_type().is_dir() {
                walk.skip_current_dir()
            }
            continue;
        };
        let Some(filename) = item.file_name().to_str() else {
            continue;
        };
        if filename.eq_ignore_ascii_case(".git")
            || is_link(&meta)
            || (!meta.is_file() && !meta.is_dir())
        {
            if item.file_type().is_dir() {
                walk.skip_current_dir();
            }
            continue;
        }
        let Some(rel) = item.path().strip_prefix(root)?.to_str() else {
            continue;
        };
        let modified = meta
            .modified()
            .map(|t| DateTime::<Utc>::from(t).to_rfc3339())
            .unwrap_or_default();
        insert.execute(params![
            root,
            rel.replace(std::path::MAIN_SEPARATOR, "/"),
            filename,
            meta.is_dir(),
            if meta.is_dir() { 0 } else { meta.len() },
            modified
        ])?;
        if meta.is_dir() && item.path().join(".git").exists() {
            walk.skip_current_dir();
        }
    }
    Ok(())
}

impl SearchIndex {
    fn new(file: &Path) -> Result<Self> {
        let db = Connection::open_with_flags(file, rusqlite::OpenFlags::SQLITE_OPEN_READ_ONLY)?;
        db.execute_batch("PRAGMA temp_store=MEMORY;
            CREATE TEMP TABLE project_files(root TEXT,rel TEXT,name TEXT,folder INTEGER,size INTEGER,modified TEXT,PRIMARY KEY(root,rel)) WITHOUT ROWID;
            CREATE TEMP TABLE search_roots(root TEXT PRIMARY KEY);")?;
        Ok(Self {
            file: file.to_owned(),
            db,
            watches: BTreeMap::new(),
        })
    }

    pub fn query(
        cache: &mut Option<Self>,
        file: &Path,
        primary: &Path,
        p: &Value,
    ) -> Result<Value> {
        if cache.as_ref().is_none_or(|index| index.file != file) {
            *cache = Some(Self::new(file)?);
        }
        let index = cache.as_mut().unwrap();
        let catalog =
            Connection::open_with_flags(primary, rusqlite::OpenFlags::SQLITE_OPEN_READ_ONLY)?;
        let mut q = catalog.prepare("SELECT local FROM repos WHERE trusted=1")?;
        let trusted = q
            .query_map([], |r| r.get(0))?
            .collect::<rusqlite::Result<BTreeSet<String>>>()?;
        let project = s(p, "op") == "projectList";
        let path = s(p, "path");
        if project {
            ensure!(project_trust(&catalog, path)?, "请先确认信任此项目");
            project_path(path, s(p, "relative"))?;
        }
        let db = &index.db;
        db.execute("DELETE FROM search_roots", [])?;
        index
            .watches
            .retain(|root, _| trusted.contains(root) && Path::new(root).join(".git").exists());
        for root in trusted {
            if project && root != path {
                continue;
            }
            if !project && !path.is_empty() && !db.query_row(
                "SELECT EXISTS(SELECT 1 FROM git_roots WHERE local=?1 AND (cloud=?2 OR (cloud>=?2||'/' AND cloud<?2||'0')))",
                params![root,path], |r|r.get::<_,bool>(0))? {continue;}
            let base = Path::new(&root);
            if !base.join(".git").exists()
                || !base.symlink_metadata().is_ok_and(|meta| !is_link(&meta))
            {
                continue;
            }
            let watch = index
                .watches
                .entry(root.clone())
                .or_insert_with(|| ProjectWatch::new(base));
            watch.update(db, &root)?;
            db.execute("INSERT INTO search_roots VALUES(?)", [root])?;
        }
        db::list_page(db, p, false, true)
    }
}

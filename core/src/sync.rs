use super::*;
use rusqlite::{params, OptionalExtension};
use std::collections::{BTreeMap, HashMap, HashSet};
use walkdir::WalkDir;

#[derive(Clone, Copy, PartialEq, serde::Deserialize)]
#[serde(rename_all = "lowercase")]
enum Mode {
    Both,
    Upload,
    Download,
}
struct Local {
    folder: bool,
    size: u64,
    modified: std::time::SystemTime,
}
impl Local {
    fn read(f: &Path) -> Result<Self> {
        let m = f.metadata()?;
        Ok(Self {
            folder: m.is_dir(),
            size: m.len(),
            modified: m.modified()?,
        })
    }
    fn stamp(&self) -> String {
        if self.folder {
            return "dir".into();
        }
        format!(
            "{}-{}",
            self.size,
            self.modified
                .duration_since(std::time::UNIX_EPOCH)
                .unwrap_or_default()
                .as_nanos()
        )
    }
}
fn stamp(f: &Path) -> Result<String> {
    Ok(Local::read(f)?.stamp())
}

#[derive(Default)]
struct Pair {
    local: Option<Local>,
    remote: Option<Node>,
    base: Option<(String, String, String)>,
}
#[derive(Clone, Copy, PartialEq)]
enum Action {
    Push,
    Pull,
    Compare,
    Delete,
    LocalOnly,
    CloudOnly,
    Forget,
}
impl Action {
    fn label(self) -> &'static str {
        match self {
            Self::Push => "待上传",
            Self::Pull => "待下载",
            Self::Compare => "待比对",
            Self::Delete => "待删除",
            Self::LocalOnly => "仅本机",
            Self::CloudOnly => "仅云端",
            Self::Forget => "",
        }
    }
}
impl Pair {
    fn folder(&self) -> bool {
        self.local.as_ref().is_some_and(|l| l.folder)
            || self.remote.as_ref().is_some_and(|n| n.folder)
    }
    fn action(&self, mode: Mode) -> Option<Action> {
        use Action::*;
        let known = self.base.is_some();
        let dirty = self
            .local
            .as_ref()
            .is_some_and(|l| self.base.as_ref().is_none_or(|(_, t, _)| *t != l.stamp()));
        let changed = self
            .remote
            .as_ref()
            .is_some_and(|n| self.base.as_ref().is_none_or(|(v, _, _)| *v != n.version));
        match (&self.local, &self.remote) {
            (None, None) => Some(Forget),
            (Some(_), None) if mode == Mode::Download => Some(LocalOnly),
            (None, Some(_)) if mode == Mode::Upload => Some(CloudOnly),
            (Some(_), None) if mode == Mode::Both && known && !dirty => Some(Delete),
            (None, Some(_)) if mode == Mode::Both && known && (!changed || self.folder()) => {
                Some(Delete)
            }
            (Some(_), None) => Some(Push),
            (None, Some(_)) => Some(Pull),
            (Some(_), Some(_)) if self.folder() => None,
            _ if mode == Mode::Upload => dirty.then_some(Push),
            _ if mode == Mode::Download => changed.then_some(Pull),
            _ if dirty && changed => Some(Compare),
            _ if dirty => Some(Push),
            _ if changed => Some(Pull),
            _ => None,
        }
    }
    fn stage(&self, db: &Connection, root: &str, p: &str, action: Action) -> Result<()> {
        let body = self.local.as_ref().map(|l| {
            let modified = chrono::DateTime::<chrono::Utc>::from(l.modified).to_rfc3339();
            json!({"path":p,"folder":l.folder,"size":if l.folder{0}else{l.size},"modified":modified}).to_string()
        });
        db.prepare_cached(
            "INSERT INTO transfers(path,root,parent,name,folder,body,phase) VALUES(?,?,?,?,?,?,?)",
        )?
        .execute(params![
            p,
            root,
            parent(p),
            name(p),
            self.folder(),
            body,
            action.label()
        ])?;
        Ok(())
    }
}
fn overlap(a: &str, b: &str) -> bool {
    let a = a.to_lowercase();
    let b = b.to_lowercase();
    a == b || a.starts_with(&format!("{b}/")) || b.starts_with(&format!("{a}/"))
}
pub fn local_overlap(a: &str, b: &str) -> bool {
    #[cfg(windows)]
    return overlap(&a.replace('\\', "/"), &b.replace('\\', "/"));
    #[cfg(not(windows))]
    overlap(a, b)
}
impl Drive {
    pub(crate) fn map(
        &self,
        path: &str,
        dirs: &[PathBuf],
        mode: &Value,
        drive: bool,
    ) -> Result<()> {
        let direction: Mode = serde_json::from_value(mode.clone()).context("请选择同步方式")?;
        ensure!(!path.is_empty(), "请选择云端子目录");
        let existing = mappings(&self.db)?;
        let mut targets = Vec::new();
        for dir in dirs {
            let local = dir.to_str().context("无法读取本地路径")?;
            let cloud = if drive {
                let child = dir
                    .file_name()
                    .and_then(|n| n.to_str())
                    .context("无法读取文件夹名")?;
                valid(child)?;
                join(path, child)
            } else {
                path.to_owned()
            };
            for (p, l) in &existing {
                ensure!(
                    !overlap(p, &cloud) && !local_overlap(l, local),
                    "「{local}」或云端「/{cloud}」与已有映射「/{p}」重叠，请调整选择"
                );
            }
            if let Some(n) = self.find(&cloud)?.filter(|n| !n.deleted) {
                ensure!(n.folder, "云端同名文件占用了目录：{cloud}");
            }
            targets.push((cloud, local));
        }
        let mut prefix = String::new();
        for part in path.split('/') {
            prefix = join(&prefix, part);
            self.ensure_cloud_dir(&prefix)?;
        }
        if drive {
            for (cloud, _) in &targets {
                self.ensure_cloud_dir(cloud)?;
            }
        }
        // Publish the selected mappings together. The drive itself is never watched.
        let tx = self.db.unchecked_transaction()?;
        for (cloud, local) in targets {
            Self::index_mapping(&tx, &cloud, local, direction)?;
        }
        tx.commit()?;
        Ok(())
    }
    fn ensure_cloud_dir(&self, path: &str) -> Result<()> {
        if let Some(n) = self.find(path)?.filter(|n| !n.deleted) {
            ensure!(n.folder, "云端同名文件占用了目录：{path}");
            Ok(())
        } else {
            self.folder(path)
        }
    }
    fn index_mapping(tx: &Connection, path: &str, local: &str, direction: Mode) -> Result<()> {
        tx.execute("INSERT INTO mappings VALUES(?,?)", [path, local])?;
        if let Some(mode) = match direction {
            Mode::Upload => Some("upload"),
            Mode::Download => Some("download"),
            Mode::Both => None,
        } {
            tx.execute("INSERT INTO one_way VALUES(?,?)", params![path, mode])?;
        }
        if let Some(repo) = git::enclosing(Path::new(local))? {
            return git::discover(tx, path, repo);
        }
        for e in fs::read_dir(local).with_context(|| format!("无法读取 {local}"))? {
            let e = e?;
            let filename = e
                .file_name()
                .into_string()
                .map_err(|_| anyhow::anyhow!("无法读取文件名"))?;
            if filename.starts_with(".yunxia-part-") || e.file_type()?.is_symlink() {
                continue;
            }
            let p = join(path, &filename);
            if e.file_type()?.is_dir() && e.path().join(".git").try_exists()? {
                git::discover(tx, &p, &e.path())?;
                continue;
            }
            let item = Pair {
                local: Some(Local::read(&e.path())?),
                remote: None,
                base: None,
            };
            if let Some(a) = item.action(direction) {
                item.stage(tx, path, &p, a)?
            }
        }
        tx.execute(
            "INSERT INTO transfers(path,root,parent,name,folder,body,phase)
            SELECT path,?1,parent,name,folder,NULL,?2 FROM nodes WHERE parent=?1 AND deleted=0
            ON CONFLICT(path) DO UPDATE SET phase='待比对'",
            params![
                path,
                if direction == Mode::Upload {
                    "仅云端"
                } else {
                    "待下载"
                }
            ],
        )?;

        Ok(())
    }
    pub(crate) fn unmap(&self, path: &str) -> Result<()> {
        let tx = self.db.unchecked_transaction()?;
        ensure!(
            tx.execute("DELETE FROM mappings WHERE path=?", [path])? == 1,
            "映射不存在"
        );
        tx.execute(
            "DELETE FROM base WHERE path>=?1||'/' AND path<?1||'0'",
            [path],
        )?;
        tx.execute("DELETE FROM one_way WHERE path=?", [path])?;
        tx.execute("DELETE FROM transfers WHERE root=?", [path])?;
        tx.execute(
            "DELETE FROM git_roots WHERE cloud=?1 OR (cloud>=?1||'/' AND cloud<?1||'0')",
            [path],
        )?;
        tx.commit()?;
        Ok(())
    }
    pub fn sync(&self, local_change: bool, report: impl Fn(&str)) -> Result<bool> {
        self.flush()?;
        let changed = self.pull()?;
        if !changed && !local_change {
            return Ok(false);
        }
        let mut errors = vec![];
        for (path, root) in mappings(&self.db)? {
            let dir: Option<String> = self
                .db
                .query_row("SELECT mode FROM one_way WHERE path=?", [&path], |r| {
                    r.get(0)
                })
                .optional()?;
            let mode = match dir.as_deref() {
                Some("upload") => Mode::Upload,
                Some("download") => Mode::Download,
                _ => Mode::Both,
            };
            if let Err(e) = self.reconcile(&path, Path::new(&root), mode, &report) {
                errors.push(format!("{path}：{e:#}"))
            }
            self.flush()?;
        }
        ensure!(errors.is_empty(), "{}", errors.join("；"));
        Ok(true)
    }
    fn inventory(&self, path: &str, root: &Path) -> Result<BTreeMap<String, Pair>> {
        ensure!(root.is_dir(), "映射目录不可用，已暂停");
        if let Some(repo) = git::enclosing(root)? {
            git::discover(&self.db, path, repo)?;
            return Ok(BTreeMap::new());
        }
        ensure!(
            self.live(path)?.folder,
            "云端映射目录已移除，请核对后取消映射"
        );
        let mut all = BTreeMap::<String, Pair>::new();
        let mut excluded = HashSet::new();
        let mut roots = self.db.prepare(
            "SELECT cloud FROM git_roots WHERE cloud=?1 OR (cloud>=?1||'/' AND cloud<?1||'0')",
        )?;
        for cloud in roots.query_map([path], |r| r.get::<_, String>(0))? {
            excluded.insert(cloud?.to_lowercase());
        }
        // A previously uploaded repository must never be materialised as a regular tree.
        let mut markers = self.db.prepare("SELECT parent FROM nodes WHERE name='.git' COLLATE NOCASE AND deleted=0 AND path>=?1||'/' AND path<?1||'0'")?;
        for cloud in markers.query_map([path], |r| r.get::<_, String>(0))? {
            excluded.insert(cloud?.to_lowercase());
        }
        if excluded.contains(&path.to_lowercase()) {
            return Ok(all);
        }
        let mut walk = WalkDir::new(root)
            .min_depth(1)
            .follow_links(false)
            .into_iter();
        while let Some(e) = walk.next() {
            let e = e?;
            let rel = e
                .path()
                .strip_prefix(root)?
                .to_str()
                .context("无法读取文件名")?
                .replace(std::path::MAIN_SEPARATOR, "/");
            if name(&rel).starts_with(".yunxia-part-") {
                continue;
            }
            ensure!(!e.path_is_symlink(), "映射内含链接，请移出：{rel}");
            let p = join(path, &rel);
            if e.file_type().is_dir() && e.path().join(".git").try_exists()? {
                git::discover(&self.db, &p, e.path())?;
                excluded.insert(p.to_lowercase());
                walk.skip_current_dir();
                continue;
            }
            if name(&rel).eq_ignore_ascii_case(".git") || excluded.contains(&p.to_lowercase()) {
                if e.file_type().is_dir() {
                    walk.skip_current_dir();
                }
                continue;
            }
            valid(&p)?;
            all.entry(p).or_default().local = Some(Local::read(e.path())?);
        }
        for n in self.subtree(path)? {
            if n.path == path {
                continue;
            }
            let p = n.path.clone();
            all.entry(p).or_default().remote = Some(n);
        }
        let mut q = self.db.prepare(
            "SELECT path,version,stamp,hash FROM base WHERE path>=?1||'/' AND path<?1||'0'",
        )?;
        let mut rows = q.query([path])?;
        while let Some(r) = rows.next()? {
            all.entry(r.get(0)?).or_default().base = Some((r.get(1)?, r.get(2)?, r.get(3)?));
        }
        if !excluded.is_empty() {
            all.retain(|key, _| {
                let lower = key.to_lowercase();
                let mut prefix = lower.as_str();
                while !prefix.is_empty() {
                    if excluded.contains(prefix) {
                        return false;
                    }
                    prefix = parent(prefix);
                }
                true
            });
        }
        let mut seen = HashMap::new();
        for (p, item) in &all {
            if item.local.is_none() && item.remote.is_none() {
                continue;
            }
            if let Some(other) = seen.insert(p.to_lowercase(), p) {
                bail!("文件名大小写冲突：{other} 和 {p}")
            }
            if let (Some(l), Some(n)) = (&item.local, &item.remote) {
                ensure!(l.folder == n.folder, "文件和文件夹同名：{p}")
            }
        }
        Ok(all)
    }

    fn reconcile(&self, path: &str, root: &Path, mode: Mode, report: &impl Fn(&str)) -> Result<()> {
        use Action::*;
        report(&format!("正在扫描 · {path}"));
        let all = self.inventory(path, root)?;
        let tx = self.db.unchecked_transaction()?;
        tx.execute("DELETE FROM transfers WHERE root=?", [path])?;
        let mut q =
            tx.prepare("SELECT cloud,local FROM git_roots WHERE cloud>=?1||'/' AND cloud<?1||'0'")?;
        for row in q.query_map([path], |r| {
            Ok((r.get::<_, String>(0)?, r.get::<_, String>(1)?))
        })? {
            let (cloud, local) = row?;
            if Path::new(&local).is_dir() {
                let folder = Node::folder(&cloud);
                tx.execute(
                    "INSERT INTO transfers VALUES(?,?,?,?,1,?,'Git')",
                    params![
                        cloud,
                        path,
                        parent(&cloud),
                        name(&cloud),
                        serde_json::to_string(&folder)?
                    ],
                )?;
            }
        }
        drop(q);
        let mut work = vec![];
        let mut removals = vec![];
        for (p, item) in all {
            let Some(action) = item.action(mode) else {
                if item.folder() && item.base.is_none() {
                    self.baseline(&p, "", "dir", "")?
                }
                continue;
            };
            if action != Forget {
                item.stage(&tx, path, &p, action)?
            }
            if matches!(action, Forget | LocalOnly | CloudOnly) {
                if item.base.is_some() {
                    tx.execute("DELETE FROM base WHERE path=?", [&p])?;
                }
            } else if item.folder() && action == Delete {
                removals.push((p, item, action))
            } else {
                work.push((p, item, action))
            }
        }
        tx.commit()?;
        work.extend(removals.into_iter().rev());
        let total = work.len();
        let mut last = std::time::Instant::now();
        for (idx, (p, item, action)) in work.into_iter().enumerate() {
            let f = root.join(&p[path.len() + 1..]);
            self.db
                .execute("UPDATE transfers SET phase='同步中' WHERE path=?", [&p])?;
            if idx == 0 || last.elapsed() >= std::time::Duration::from_millis(650) {
                report(&format!("正在同步 {}/{} · {}", idx + 1, total, name(&p)));
                last = std::time::Instant::now()
            }
            let result = if item.folder() {
                self.sync_dir(&p, &f, item, action)
            } else {
                self.sync_file(&p, &f, item, action)
            };
            if let Err(e) = result {
                self.db
                    .execute("UPDATE transfers SET phase='同步失败' WHERE path=?", [&p])?;
                return Err(e).with_context(|| p);
            }
            self.db
                .execute("DELETE FROM transfers WHERE path=?", [&p])?;
            if (idx + 1) % 512 == 0 {
                self.flush()?
            }
        }
        Ok(())
    }
    fn sync_dir(&self, p: &str, f: &Path, item: Pair, action: Action) -> Result<()> {
        if action == Action::Delete {
            if f.is_dir() && fs::read_dir(f)?.next().is_none() {
                fs::remove_dir(f)?
            }
            if let Some(mut n) = item.remote {
                let children: bool = self.db.query_row(
                    "SELECT EXISTS(SELECT 1 FROM nodes WHERE parent=? AND deleted=0)",
                    [p],
                    |r| r.get(0),
                )?;
                if !children {
                    self.delete_one(&mut n)?
                }
            }
            self.db.execute("DELETE FROM base WHERE path=?", [p])?;
            return Ok(());
        }
        if action == Action::Push {
            self.ensure_parents(p)?;
            self.folder(p)?
        } else {
            fs::create_dir_all(f)?
        }
        self.baseline(p, "", "dir", "")
    }
    fn sync_file(&self, p: &str, f: &Path, pair: Pair, action: Action) -> Result<()> {
        let Pair {
            local,
            remote,
            base,
        } = pair;
        let t = local.as_ref().map(Local::stamp).unwrap_or_default();
        let dirty = local.is_some() && base.as_ref().is_none_or(|(_, old, _)| t != *old);
        let large_push = action == Action::Push
            && local
                .as_ref()
                .is_some_and(|l| l.size > oss::MULTIPART_THRESHOLD);
        let hash = if dirty || large_push {
            files::digest(f)?
        } else {
            base.as_ref().map(|b| b.2.clone()).unwrap_or_default()
        };
        let edited = dirty && base.as_ref().is_none_or(|(_, _, h)| *h != hash);
        if action == Action::Delete {
            if let Some(mut n) = remote {
                self.delete_one(&mut n)?
            }
            if local.is_some() {
                ensure!(stamp(f)? == t, "文件正在修改");
                fs::remove_file(f)?
            }
            self.db.execute("DELETE FROM base WHERE path=?", [p])?;
            return Ok(());
        }
        if let Some(n) = &remote {
            if local.is_some() && !hash.is_empty() && n.hash == hash {
                return self.baseline(p, &n.version, &t, &hash);
            }
            if action != Action::Push {
                if edited {
                    let conflict =
                        f.with_file_name(format!("冲突副本-{}-{}", &uuid()[..8], name(p)));
                    fs::copy(f, &conflict)?;
                }
                return self.pull_file(n, f, local.is_some());
            }
        }
        self.ensure_parents(p)?;
        self.push_file(p, f, &t, hash)
    }
    fn baseline(&self, p: &str, v: &str, stamp: &str, hash: &str) -> Result<()> {
        self.db.execute(
            "INSERT OR REPLACE INTO base VALUES(?,?,?,?)",
            params![p, v, stamp, hash],
        )?;
        Ok(())
    }
    fn ensure_parents(&self, p: &str) -> Result<()> {
        let dir = parent(p);
        if !dir.is_empty() && self.find(dir)?.is_none_or(|n| n.deleted) {
            self.ensure_parents(dir)?;
            self.folder(dir)?;
        }
        Ok(())
    }
    fn push_file(&self, p: &str, f: &Path, t: &str, hash: String) -> Result<()> {
        ensure!(stamp(f)? == t, "文件写入中，请稍后重试");
        let n = self.upload(p, f, hash)?;
        self.baseline(p, &n.version, t, &n.hash)
    }
    fn pull_file(&self, n: &Node, f: &Path, overwrite: bool) -> Result<()> {
        fs::create_dir_all(f.parent().unwrap())?;
        let hash = self.fetch(n, f, overwrite)?;
        self.baseline(&n.path, &n.version, &stamp(f)?, &hash)
    }
}

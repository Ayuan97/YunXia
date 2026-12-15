mod db;
mod files;
pub mod git;
mod journal;
pub mod notes;
mod oss;
mod sync;

use anyhow::{bail, ensure, Context, Result};
use db::Node;
pub use db::{list, mappings, state};
pub use oss::{Config, Oss};
use rusqlite::Connection;
use serde_json::{json, Value};
use std::{
    fs,
    io::Read,
    path::{Path, PathBuf},
};
pub use sync::local_overlap;

pub struct Drive {
    db: Connection,
    device: String,
    cloud: Oss,
    note_heads: std::cell::RefCell<Vec<(String, String)>>,
}
pub fn open(file: &Path) -> Result<Connection> {
    let db = Connection::open(file)?;
    db::init(&db)?;
    Ok(db)
}
pub fn mapped_roots(file: &Path) -> Result<Vec<String>> {
    let db = Connection::open_with_flags(file, rusqlite::OpenFlags::SQLITE_OPEN_READ_ONLY)?;
    Ok(mappings(&db)?.into_iter().map(|x| x.1).collect())
}
pub fn read_index(file: &Path, method: &str, p: &Value) -> Result<Value> {
    let db = Connection::open_with_flags(file, rusqlite::OpenFlags::SQLITE_OPEN_READ_ONLY)?;
    if method == "state" {
        state(&db)
    } else if method == "folders" {
        db::folders(&db, p)
    } else {
        list(&db, p, method == "trash")
    }
}
fn s<'a>(p: &'a Value, k: &str) -> &'a str {
    p[k].as_str().unwrap_or("")
}
fn uuid() -> String {
    uuid::Uuid::new_v4().to_string()
}
fn name(path: &str) -> &str {
    path.rsplit('/').next().unwrap()
}
fn parent(path: &str) -> &str {
    path.rsplit_once('/').map_or("", |t| t.0)
}
fn join(p: &str, n: &str) -> String {
    if p.is_empty() {
        n.into()
    } else {
        format!("{p}/{n}")
    }
}
fn valid(path: &str) -> Result<()> {
    for n in path.split('/') {
        let first = n.split('.').next().unwrap().trim_end().to_ascii_uppercase();
        let device = matches!(first.as_str(), "CON" | "AUX" | "PRN" | "NUL")
            || ((first.starts_with("COM") || first.starts_with("LPT"))
                && first.len() == 4
                && first.as_bytes()[3].is_ascii_digit());
        ensure!(
            !n.is_empty()
                && !n.ends_with(['.', ' '])
                && !device
                && !n
                    .chars()
                    .any(|c| c.is_control() || "<>:\"\\|?*".contains(c)),
            "不支持此名称：{n}"
        );
    }
    Ok(())
}
fn now() -> String {
    chrono::Utc::now().to_rfc3339()
}
impl Drive {
    pub fn new(file: &Path, cloud: Oss) -> Result<Self> {
        let db = Connection::open(file)?;
        let device = db::init(&db)?;
        Ok(Self { db, device, cloud, note_heads: Default::default() })
    }
    pub fn config(&self) -> &Config {
        &self.cloud.cfg
    }
    pub fn draft_store(&self) -> Oss {
        self.cloud.clone()
    }
    pub fn roots(&self) -> Result<Vec<String>> {
        Ok(mappings(&self.db)?.into_iter().map(|x| x.1).collect())
    }
    pub fn git_roots(&self) -> Result<Vec<PathBuf>> {
        let mut query = self.db.prepare("SELECT DISTINCT local FROM git_roots ORDER BY local")?;
        let rows = query.query_map([], |row| row.get::<_, String>(0).map(PathBuf::from))?;
        Ok(rows.collect::<rusqlite::Result<_>>()?)
    }
    pub fn run(&self, method: &str, p: &Value, paths: &[PathBuf]) -> Result<Value> {
        let path = s(p, "path");
        let target = s(p, "parent");
        for t in [path, target] {
            if !t.is_empty() {
                valid(t)?
            }
        }
        if matches!(method, "rename" | "mkdir") {
            let n = s(p, "name");
            ensure!(!n.contains('/'), "名称中不能含有 /");
            valid(n)?;
        }
        match method {
            "preview" | "download" => {
                let n = self.live(path)?;
                ensure!(!n.folder, "请选择文件");
                let data = if method == "preview" {
                    self.preview(&n)?
                } else {
                    self.fetch(&n, &paths[0], true)?;
                    json!(true)
                };
                self.db.execute(
                    "INSERT OR REPLACE INTO recent VALUES(?,?)",
                    rusqlite::params![path, chrono::Utc::now().timestamp_millis()],
                )?;
                return Ok(data);
            }
            "versions" => return self.versions(path),
            "unmap" => {
                self.unmap(path)?;
                return Ok(json!(true));
            }

            _ => {}
        }
        self.flush()?;
        self.pull()?;
        let result = self.edit(method, p, paths);
        self.flush()?;
        result?;
        Ok(json!(true))
    }
    fn edit(&self, m: &str, p: &Value, paths: &[PathBuf]) -> Result<()> {
        let path = s(p, "path");
        let target = s(p, "parent");
        let title = s(p, "name");
        if !target.is_empty() {
            ensure!(self.live(target)?.folder, "请选择目标文件夹")
        }
        match m {
            "mkdir" => {
                let dest = join(target, title);
                self.absent(&dest)?;
                self.folder(&dest)?;
            }
            "upload" => {
                for f in paths {
                    let dest = join(
                        target,
                        f.file_name()
                            .and_then(|n| n.to_str())
                            .context("文件名无效")?,
                    );
                    valid(&dest)?;
                    if let Some(n) = self.find(&dest)?.filter(|n| !n.deleted) {
                        // A retried batch may include files already committed before the interruption.
                        ensure!(
                            paths.len() > 1
                                && !n.folder
                                && !n.hash.is_empty()
                                && n.size == f.metadata()?.len()
                                && n.hash == files::digest(f)?,
                            "已有同名项目：{dest}"
                        );
                        continue;
                    }
                    self.upload(&dest, f, files::digest(f)?)
                        .with_context(|| dest)?;
                }
            }
            "delete" => self.remove_tree(path)?,
            "rename" | "move" | "copy" => {
                let dest = if m == "rename" {
                    join(parent(path), title)
                } else {
                    join(target, name(path))
                };
                self.transfer(path, &dest, m != "copy")?
            }
            "addTag" => {
                ensure!(!title.trim().is_empty(), "标签名不能为空");
                self.tag(uuid(), title.trim().into(), s(p, "color").into(), false)?
            }
            "removeTag" => self.tag(s(p, "id").into(), String::new(), String::new(), true)?,
            "decorate" => {
                let mut n = self.live(path)?;
                n.tags = serde_json::from_value(p["tags"].clone())?;
                if n.folder {
                    n.icon = s(p, "icon").into();
                    n.color = s(p, "color").into()
                }
                self.save(&mut n)?
            }
            "restore" | "undelete" => self.restore(
                path,
                if m == "restore" {
                    Some(s(p, "id"))
                } else {
                    None
                },
            )?,
            "map" => self.map(path, paths, &p["mode"], p["folders"].is_array())?,
            "rescan" => self.rescan()?,
            _ => bail!("不支持的操作"),
        }
        Ok(())
    }
}

use super::*;
use base64::{engine::general_purpose::STANDARD, Engine};
use rusqlite::{params, OptionalExtension};
use serde::{Deserialize, Serialize};

mod sync;
pub(crate) const HEAD: &str = ".yunxia/heads/notes-";
const IMAGE_LIMIT: usize = 8 << 20;

pub(crate) fn init(db: &Connection) -> Result<()> {
    // A revision can arrive before its parents when devices publish independently.
    db.execute_batch(
        "
    CREATE TABLE IF NOT EXISTS note_versions(
        rev TEXT PRIMARY KEY, id TEXT, stamp INTEGER, body TEXT, pending INTEGER);
    CREATE INDEX IF NOT EXISTS note_history ON note_versions(id,stamp);
    CREATE INDEX IF NOT EXISTS note_queue ON note_versions(pending,stamp);
    CREATE TABLE IF NOT EXISTS note_retired(id TEXT,rev TEXT,PRIMARY KEY(id,rev));
    CREATE VIEW IF NOT EXISTS note_heads AS SELECT * FROM note_versions v WHERE NOT EXISTS
        (SELECT 1 FROM note_retired r WHERE r.id=v.id AND r.rev=v.rev);
    CREATE TABLE IF NOT EXISTS note_cursors(device TEXT PRIMARY KEY,seq INTEGER,etag TEXT);
    CREATE TABLE IF NOT EXISTS note_images(hash TEXT PRIMARY KEY,data TEXT,uploaded INTEGER);",
    )?;
    Ok(())
}

#[derive(Serialize, Deserialize, PartialEq)]
struct Link {
    kind: String,
    path: String,
    name: String,
}

#[derive(Serialize, Deserialize)]
struct Note {
    id: String,
    rev: String,
    title: String,
    body: String,
    tag: String,
    pinned: bool,
    links: Vec<Link>,
    deleted: bool,
    #[serde(default)]
    device: String,
    #[serde(default)]
    modified: String,
    #[serde(default)]
    parents: Vec<String>,
}

impl Note {
    fn validate(&self) -> Result<()> {
        ensure!(self.body.len() <= 2 << 20, "单篇笔记正文不能超过 2 MB");
        for link in &self.links {
            match link.kind.as_str() {
                "file" | "folder" => valid(&link.path)?,
                "project" => check_hash(&link.path)?,
                _ => bail!("无法识别的关联类型"),
            }
        }
        Ok(())
    }

    fn insert(&self, db: &Connection, pending: bool) -> Result<()> {
        let stamp = chrono::DateTime::parse_from_rfc3339(&self.modified)?.timestamp_millis();
        db.execute(
            "INSERT OR IGNORE INTO note_versions VALUES(?,?,?,?,?)",
            params![
                self.rev,
                self.id,
                stamp,
                serde_json::to_string(self)?,
                pending
            ],
        )?;
        for parent in &self.parents {
            db.execute(
                "INSERT OR IGNORE INTO note_retired VALUES(?,?)",
                params![self.id, parent],
            )?;
        }
        Ok(())
    }

    fn save(mut self, db: &Connection, op: &str) -> Result<Value> {
        self.validate()?;
        self.parents.clear();
        if self.id.is_empty() {
            self.id = uuid();
        } else {
            let (body, pending, stamp): (String, i64, i64) = db
                .query_row(
                    "SELECT body,pending,stamp FROM note_versions WHERE id=? AND rev=?",
                    params![self.id, self.rev],
                    |r| Ok((r.get(0)?, r.get(1)?, r.get(2)?)),
                )
                .context("笔记版本已变化，请重新打开")?;
            let previous: Note = serde_json::from_str(&body)?;
            if op == "resolve" {
                let mut q = db.prepare("SELECT rev FROM note_heads WHERE id=?")?;
                self.parents = q
                    .query_map([&self.id], |r| r.get(0))?
                    .collect::<rusqlite::Result<_>>()?;
                ensure!(self.parents.contains(&self.rev), "请重新选择要保留的版本");
            } else if op == "save"
                && pending == 1
                && !self.deleted
                && !previous.deleted
                && chrono::Utc::now().timestamp_millis() - stamp < 5000
                && previous.links == self.links
                && previous.pinned == self.pinned
                && previous.tag == self.tag
                && db.query_row(
                    "SELECT EXISTS(SELECT 1 FROM note_heads WHERE rev=?)",
                    [&self.rev],
                    |r| r.get::<_, bool>(0),
                )?
            {
                // Coalesce a burst of edits until the upload batch has been sealed.
                db.execute("DELETE FROM note_versions WHERE rev=?", [&self.rev])?;
                self.parents = previous.parents;
            } else {
                self.parents.push(self.rev.clone());
            }
        }
        self.rev = uuid();
        self.modified = now();
        self.device = db.query_row("SELECT val FROM settings WHERE id='device'", [], |r| {
            r.get(0)
        })?;
        self.insert(db, true)?;
        let conflict = db.query_row(
            "SELECT count(*)>1 FROM note_heads WHERE id=? AND NOT json_extract(body,'$.deleted')",
            [&self.id],
            |r| r.get::<_, bool>(0),
        )?;
        let mut value = serde_json::to_value(self)?;
        value["device"] = json!("本机");
        value["pending"] = json!(true);
        value["conflict"] = json!(conflict);
        Ok(value)
    }
}

fn list(db: &Connection, history: Option<&str>) -> Result<Vec<Value>> {
    let sql = if history.is_some() {
        "SELECT body,pending,0 FROM note_versions WHERE id=? ORDER BY stamp DESC,rowid DESC"
    } else {
        "SELECT body,pending,sum(NOT json_extract(body,'$.deleted')) OVER (PARTITION BY id)>1
         FROM note_heads ORDER BY json_extract(body,'$.pinned') DESC,stamp DESC"
    };
    let device: String = db.query_row("SELECT val FROM settings WHERE id='device'", [], |r| {
        r.get(0)
    })?;
    let mut q = db.prepare(sql)?;
    let mut rows = q.query(rusqlite::params_from_iter(history))?;
    let mut values = Vec::new();
    while let Some(row) = rows.next()? {
        let mut v: Value = serde_json::from_str(&row.get::<_, String>(0)?)?;
        let source = s(&v, "device");
        v["device"] = if source == device {
            json!("本机")
        } else {
            json!(format!("设备 {:.8}", source))
        };
        v["pending"] = json!(row.get::<_, i64>(1)? != 0);
        v["conflict"] = json!(row.get::<_, bool>(2)?);
        values.push(v)
    }
    Ok(values)
}

pub(crate) fn relink(db: &Connection, from: &str, to: &str) -> Result<()> {
    let tx = db.unchecked_transaction()?;
    let prefix = format!("{from}/");
    let mut q = tx.prepare("SELECT body FROM note_heads WHERE NOT json_extract(body,'$.deleted') AND json_array_length(body,'$.links')>0")?;
    let bodies = q
        .query_map([], |r| r.get(0))?
        .collect::<rusqlite::Result<Vec<String>>>()?;
    drop(q);
    for body in bodies {
        let mut note: Note = serde_json::from_str(&body)?;
        let mut changed = false;
        for link in &mut note.links {
            if link.kind != "project" && (link.path == from || link.path.starts_with(&prefix)) {
                link.path = format!("{to}{}", &link.path[from.len()..]);
                link.name = name(&link.path).to_owned();
                changed = true;
            }
        }
        if changed {
            note.save(&tx, "relink")?;
        }
    }
    tx.commit()?;
    Ok(())
}

// Only an opaque project ID and display name travel with a note.
fn projects(primary: &Path) -> Result<Value> {
    let db = Connection::open_with_flags(primary, rusqlite::OpenFlags::SQLITE_OPEN_READ_ONLY)?;
    let mut q = db.prepare("SELECT r.local,coalesce((SELECT url FROM git_bindings b WHERE b.local=r.local AND url<>'' ORDER BY remote='origin' DESC, remote LIMIT 1),r.local) FROM repos r ORDER BY r.local")?;
    let entries = q.query_map([], |r| {
        let local:String = r.get(0)?;
        let key:String = r.get(1)?;
        let id = blake3::hash(key.trim_end_matches(".git").as_bytes()).to_hex().to_string();
        Ok(json!({"kind":"project","path":id,"name":Path::new(&local).file_name().and_then(|v|v.to_str()).unwrap_or("项目"),"local":local}))
    })?.collect::<rusqlite::Result<Vec<_>>>()?;
    Ok(json!(entries))
}

fn check_hash(hash: &str) -> Result<()> {
    ensure!(
        hash.len() == 64 && hash.bytes().all(|b| b.is_ascii_hexdigit()),
        "无效的资源标识"
    );
    Ok(())
}

fn image_id(data: &str) -> Result<String> {
    let (mime, raw) = data.split_once(";base64,").context("图片数据无效")?;
    ensure!(
        matches!(
            mime,
            "data:image/png" | "data:image/jpeg" | "data:image/webp" | "data:image/gif"
        ),
        "不支持该图片格式"
    );
    ensure!(
        raw.len() <= IMAGE_LIMIT.div_ceil(3) * 4 && STANDARD.decode(raw)?.len() <= IMAGE_LIMIT,
        "图片大小上限为 8 MB"
    );
    Ok(blake3::hash(data.as_bytes()).to_hex().to_string())
}

pub fn command(
    file: &Path,
    primary: &Path,
    p: &Value,
    cloud: impl FnOnce() -> Result<Oss>,
) -> Result<Value> {
    let mut db = Connection::open(file)?;
    let op = s(p, "op");
    match op {
        "projects" => projects(primary),
        "entry" => {
            let query = json!({"scope":"linked","path":s(p,"path"),"limit":1});
            Ok(db::list(&db, &query, false)?["items"][0].clone())
        }
        "list" => Ok(json!({"notes":list(&db,None)?})),
        "history" => Ok(json!(list(&db, Some(s(p, "id")))?)),
        "save" | "resolve" | "restore" => {
            let note: Note = serde_json::from_value(p["note"].clone())?;
            let tx = db.transaction_with_behavior(rusqlite::TransactionBehavior::Immediate)?;
            let value = note.save(&tx, op)?;
            tx.commit()?;
            Ok(value)
        }
        "image" => {
            let data = s(p, "data");
            let hash = image_id(data)?;
            db.execute(
                "INSERT OR IGNORE INTO note_images VALUES(?,?,0)",
                params![hash, data],
            )?;
            Ok(json!(hash))
        }
        "readImage" => {
            let hash = s(p, "hash");
            check_hash(hash)?;
            let saved: Option<String> = db
                .query_row("SELECT data FROM note_images WHERE hash=?", [hash], |r| {
                    r.get(0)
                })
                .optional()?;
            if let Some(data) = saved {
                return Ok(json!(data));
            }
            let mut data = String::new();
            cloud()?
                .get(&format!(".yunxia/notes/images/{hash}"), "")?
                .take((12 << 20) + 1)
                .read_to_string(&mut data)?;
            ensure!(image_id(&data)? == hash, "图片校验失败");
            db.execute(
                "INSERT OR IGNORE INTO note_images VALUES(?,?,1)",
                params![hash, data],
            )?;
            Ok(json!(data))
        }
        _ => bail!("未知笔记操作"),
    }
}

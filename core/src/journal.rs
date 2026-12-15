use super::*;
use rusqlite::{params, OptionalExtension};
use serde::{Deserialize, Serialize};
use std::io::{BufRead, BufReader, Write};
const HEADS: &str = ".yunxia/heads/";
const SNAP: &str = ".yunxia/heads/index.zst";
#[derive(Serialize, Deserialize)]
pub(crate) enum Change {
    File(Node),
    Tag {
        id: String,
        name: String,
        color: String,
        deleted: bool,
        stamp: String,
    },
}
impl Change {
    fn apply(&self, db: &Connection) -> Result<()> {
        match self {
            Self::File(n) => {
                db.execute("INSERT INTO nodes VALUES(?,?,?,?,?,?,?) ON CONFLICT(path) DO UPDATE SET folder=excluded.folder,deleted=excluded.deleted,stamp=excluded.stamp,body=excluded.body WHERE excluded.stamp>nodes.stamp",
 params![n.path,parent(&n.path),name(&n.path),n.folder,n.deleted,n.stamp,serde_json::to_string(n)?])?;
            }
            Self::Tag {
                id,
                name,
                color,
                deleted,
                stamp,
            } => {
                db.execute("INSERT INTO tags VALUES(?,?,?,?,?) ON CONFLICT(id) DO UPDATE SET name=excluded.name,color=excluded.color,deleted=excluded.deleted,stamp=excluded.stamp WHERE excluded.stamp>tags.stamp",params![id,name,color,deleted,stamp])?;
            }
        }
        Ok(())
    }
}
fn batch(device: &str, seq: i64) -> String {
    format!(".yunxia/log/{device}/{seq}.zst")
}
impl Drive {
    fn stamp(&self) -> Result<String> {
        let last:String=self.db.query_row("SELECT max(ifnull((SELECT max(stamp) FROM nodes),''),ifnull((SELECT max(stamp) FROM tags),''))",[],|r|r.get(0))?;
        let next = last
            .get(..19)
            .and_then(|s| s.parse::<i64>().ok())
            .unwrap_or(0)
            + 1;
        Ok(format!(
            "{:019}-{}",
            next.max(chrono::Utc::now().timestamp_micros()),
            self.device
        ))
    }
    fn record(&self, v: Change) -> Result<()> {
        let tx = if self.db.is_autocommit() {
            Some(self.db.unchecked_transaction()?)
        } else {
            None
        };
        v.apply(&self.db)?;
        self.db.execute(
            "INSERT INTO pending(body) VALUES(?)",
            [serde_json::to_string(&v)?],
        )?;
        if let Some(tx) = tx {
            tx.commit()?
        }
        Ok(())
    }
    pub(crate) fn tag(&self, id: String, name: String, color: String, deleted: bool) -> Result<()> {
        self.record(Change::Tag {
            id,
            name,
            color,
            deleted,
            stamp: self.stamp()?,
        })
    }
    pub(crate) fn save(&self, n: &mut Node) -> Result<()> {
        n.stamp = self.stamp()?;
        self.record(Change::File(n.clone()))
    }
    fn cursor(&self, d: &str) -> Result<(i64, String)> {
        Ok(self
            .db
            .query_row("SELECT seq,etag FROM cursors WHERE device=?", [d], |r| {
                Ok((r.get(0)?, r.get(1)?))
            })
            .optional()?
            .unwrap_or_default())
    }
    pub fn flush(&self) -> Result<()> {
        let mut q = self
            .db
            .prepare("SELECT seq,body FROM pending ORDER BY seq LIMIT 4096")?;
        loop {
            let mut buf = Vec::new();
            let mut last = 0;
            let mut rows = q.query([])?;
            while let Some(r) = rows.next()? {
                last = r.get(0)?;
                writeln!(buf, "{}", r.get::<_, String>(1)?)?
            }
            drop(rows);
            if last == 0 {
                break;
            }
            let d = &self.device;
            let seq = self.cursor(d)?.0 + 1;
            self.cloud
                .put(&batch(d, seq), zstd::encode_all(&buf[..], 3)?)?;
            self.cloud
                .put(&format!("{HEADS}{d}"), seq.to_string().into_bytes())?;
            let tx = self.db.unchecked_transaction()?;
            tx.execute(
                "INSERT OR REPLACE INTO cursors VALUES(?,?,'')",
                params![d, seq],
            )?;
            tx.execute("DELETE FROM pending WHERE seq<=?", [last])?;
            tx.commit()?;
            if seq % 128 == 0 {
                self.snapshot()?
            }
        }
        Ok(())
    }
    // The snapshot contains shared entries and cursors only. Local paths and keys stay on this device.
    fn snapshot(&self) -> Result<()> {
        let mut z = zstd::Encoder::new(Vec::new(), 3)?;
        let mut q = self.db.prepare("SELECT device,seq FROM cursors")?;
        let cursors = q
            .query_map([], |r| Ok((r.get::<_, String>(0)?, r.get::<_, i64>(1)?)))?
            .collect::<rusqlite::Result<Vec<_>>>()?;
        writeln!(z, "{}", serde_json::to_string(&cursors)?)?;
        for sql in ["SELECT json_object('File',json(body)) FROM nodes","SELECT json_object('Tag',json_object('id',id,'name',name,'color',color,'deleted',json(iif(deleted,'true','false')),'stamp',stamp)) FROM tags"]{
 let mut q=self.db.prepare(sql)?;
 let mut rows=q.query([])?;
 while let Some(r)=rows.next()?{writeln!(z,"{}",r.get::<_,String>(0)?)?}
 }
        self.cloud.put(SNAP, z.finish()?)?;
        Ok(())
    }
    fn import(&self, key: &str, cursor: Option<(&str, i64, &str)>) -> Result<()> {
        let mut lines = BufReader::new(zstd::Decoder::new(self.cloud.get(key, "")?)?).lines();
        let tx = self.db.unchecked_transaction()?;
        if let Some((d, seq, etag)) = cursor {
            tx.execute(
                "INSERT OR REPLACE INTO cursors VALUES(?,?,?)",
                params![d, seq, etag],
            )?;
        } else {
            let cursors: Vec<(String, i64)> =
                serde_json::from_str(&lines.next().context("快照为空")??)?;
            for (d, n) in cursors {
                tx.execute("INSERT INTO cursors VALUES(?,?,'')", params![d, n])?;
            }
        }
        for line in lines {
            let change = serde_json::from_str::<Change>(&line?)?;
            if let Change::File(n) = &change {
                valid(&n.path)?
            }
            change.apply(&tx)?
        }
        tx.commit()?;
        Ok(())
    }
    pub fn pull(&self) -> Result<bool> {
        let mut heads = vec![];
        self.cloud.list(HEADS, |o| {
            heads.push(o);
            Ok(())
        })?;
        self.note_heads.replace(heads.iter().filter_map(|h| {
            let id = h.key.strip_prefix(notes::HEAD)?;
            (id != self.device && uuid::Uuid::parse_str(id).is_ok()).then(|| (id.to_owned(), h.etag.clone()))
        }).collect());
        let mut changed = false;
        if heads.iter().any(|o| o.key == SNAP)
            && self
                .db
                .query_row("SELECT count(*) FROM cursors", [], |r| r.get::<_, i64>(0))?
                == 0
        {
            self.import(SNAP, None)?;
            changed = true;
        }
        for h in heads {
            let d = h.key.trim_start_matches(HEADS);
            if d == self.device || uuid::Uuid::parse_str(d).is_err() {
                continue;
            }
            let (n, etag) = self.cursor(d)?;
            if etag == h.etag && !etag.is_empty() {
                continue;
            }
            let end = self.cloud.get(&h.key, "")?.text()?.parse::<i64>()?;
            for seq in n + 1..=end {
                self.import(
                    &batch(d, seq),
                    Some((d, seq, if seq == end { &h.etag } else { "" })),
                )?;
                changed = true;
            }
            if end == n {
                self.db.execute(
                    "UPDATE cursors SET etag=? WHERE device=?",
                    params![h.etag, d],
                )?;
            }
        }
        Ok(changed)
    }
}

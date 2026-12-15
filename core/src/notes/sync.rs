use super::*;
use std::io::{BufRead, BufReader, Write};

fn batch(device: &str, seq: i64) -> String {
    format!(".yunxia/notes/log/{device}/{seq}.zst")
}

impl Drive {
    fn note_cursor(&self, device: &str) -> Result<(i64, String)> {
        Ok(self
            .db
            .query_row(
                "SELECT seq,etag FROM note_cursors WHERE device=?",
                [device],
                |r| Ok((r.get(0)?, r.get(1)?)),
            )
            .optional()?
            .unwrap_or_default())
    }

    // Only upload pasted images when a saved note actually references them.
    fn send_images(&self, body: &str) -> Result<()> {
        for suffix in body.split("note-image:").skip(1) {
            let Some(hash) = suffix.get(..64) else {
                continue;
            };
            if !hash.bytes().all(|c| c.is_ascii_hexdigit()) {
                continue;
            }
            let data: Option<String> = self
                .db
                .query_row(
                    "SELECT data FROM note_images WHERE hash=? AND uploaded=0",
                    [hash],
                    |r| r.get(0),
                )
                .optional()?;
            if let Some(data) = data {
                self.cloud
                    .put(&format!(".yunxia/notes/images/{hash}"), data.into_bytes())?;
                self.db
                    .execute("UPDATE note_images SET uploaded=1 WHERE hash=?", [hash])?;
            }
        }
        Ok(())
    }

    // 1 = local draft, 2 = sealed for upload. Retrying a failed publish reuses
    // the exact same batch, even if the user has continued typing offline.
    fn publish_notes(&self) -> Result<bool> {
        let cutoff = chrono::Utc::now().timestamp_millis() - 5000;
        let due:bool=self.db.query_row(
            "SELECT EXISTS(SELECT 1 FROM note_versions WHERE pending=2 OR (pending=1 AND stamp<=?))",
            [cutoff],|r|r.get(0))?;
        if !due {
            return Ok(false);
        }
        self.db.execute(
            "UPDATE note_versions SET pending=2 WHERE rowid IN
            (SELECT rowid FROM note_versions WHERE pending=1 AND stamp<=?
             AND NOT EXISTS(SELECT 1 FROM note_versions WHERE pending=2)
             ORDER BY stamp,rowid LIMIT 32)",
            [cutoff],
        )?;
        let mut q = self
            .db
            .prepare("SELECT body FROM note_versions WHERE pending=2 ORDER BY rowid")?;
        let bodies = q
            .query_map([], |r| r.get(0))?
            .collect::<rusqlite::Result<Vec<String>>>()?;
        if bodies.is_empty() {
            return Ok(false);
        }
        let mut encoder = zstd::Encoder::new(Vec::new(), 3)?;
        for body in bodies {
            self.send_images(&body)?;
            writeln!(encoder, "{body}")?;
        }
        let seq = self.note_cursor(&self.device)?.0 + 1;
        self.cloud
            .put(&batch(&self.device, seq), encoder.finish()?)?;
        self.cloud.put(
            &format!("{HEAD}{}", self.device),
            seq.to_string().into_bytes(),
        )?;
        let tx = self.db.unchecked_transaction()?;
        tx.execute(
            "INSERT OR REPLACE INTO note_cursors VALUES(?,?,'')",
            params![self.device, seq],
        )?;
        tx.execute("UPDATE note_versions SET pending=0 WHERE pending=2", [])?;
        tx.commit()?;
        Ok(true)
    }

    fn import_notes(&self, device: &str, etag: &str) -> Result<bool> {
        let (start, old) = self.note_cursor(device)?;
        if old == etag && !etag.is_empty() {
            return Ok(false);
        }
        let end = self
            .cloud
            .get(&format!("{HEAD}{device}"), "")?
            .text()?
            .parse::<i64>()?;
        for seq in start + 1..=end {
            let reader = zstd::Decoder::new(self.cloud.get(&batch(device, seq), "")?)?;
            let mut notes = Vec::new();
            for line in BufReader::new(reader).lines() {
                let note: Note = serde_json::from_str(&line?)?;
                note.validate()?;
                ensure!(
                    note.device == device
                        && uuid::Uuid::parse_str(&note.id).is_ok()
                        && uuid::Uuid::parse_str(&note.rev).is_ok(),
                    "笔记版本标识无效"
                );
                notes.push(note);
            }
            let tx = self.db.unchecked_transaction()?;
            for note in notes {
                note.insert(&tx, false)?;
            }
            tx.execute(
                "INSERT OR REPLACE INTO note_cursors VALUES(?,?,?)",
                params![device, seq, if seq == end { etag } else { "" }],
            )?;
            tx.commit()?;
        }
        if start == end {
            self.db.execute(
                "UPDATE note_cursors SET etag=? WHERE device=?",
                params![etag, device],
            )?;
        }
        Ok(end > start)
    }

    pub fn sync_notes(&self) -> Result<bool> {
        let mut changed = self.publish_notes()?;
        for (device, etag) in self.note_heads.borrow().iter() {
            changed |= self.import_notes(device, etag)?;
        }
        Ok(changed)
    }
}

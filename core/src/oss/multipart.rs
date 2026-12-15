use super::*;
use md5::Md5;
use rusqlite::{params, Connection, OptionalExtension};
use std::{fs::File, io::Read, path::Path};

#[derive(Deserialize)]
#[serde(rename_all = "PascalCase")]
struct Part {
    part_number: u64,
    size: u64,
    #[serde(rename = "ETag")]
    etag: String,
}

impl Part {
    fn matches(&self, bytes: &[u8]) -> bool {
        // UploadPart ETags are MD5 values, unlike the final multipart object ETag.
        self.size == bytes.len() as u64
            && self
                .etag
                .trim_matches('"')
                .eq_ignore_ascii_case(&hex::encode(Md5::digest(bytes)))
    }
}

#[derive(Deserialize)]
#[serde(rename_all = "PascalCase")]
struct PartsPage {
    is_truncated: bool,
    next_part_number_marker: Option<u64>,
    #[serde(default)]
    part: Vec<Part>,
}

impl Oss {
    pub(crate) fn upload(
        &self,
        db: &Connection,
        key: &str,
        path: &Path,
        hash: &str,
    ) -> Result<String> {
        let mut file = File::open(path)?;
        let meta = file.metadata()?;
        let len = meta.len();
        let chunk = (16 * 1024 * 1024).max(len.div_ceil(10000));
        let saved = self.resume_upload(db, key, hash, len, chunk)?;
        if len <= MULTIPART_THRESHOLD {
            return version(self.send(
                Method::PUT,
                key,
                &[],
                Some(Body::sized(file, len)),
                None,
            )?);
        }

        let (id, mut completed) = match saved {
            Some(session) => session,
            None => (
                self.start_upload(db, key, hash, len, chunk)?,
                BTreeMap::new(),
            ),
        };
        let modified = meta.modified()?;
        let mut content = blake3::Hasher::new();
        let mut out = String::from("<CompleteMultipartUpload>");
        for i in 1..=len.div_ceil(chunk) {
            let offset = (i - 1) * chunk;
            let size = chunk.min(len - offset);
            let mut buf = vec![0; size as usize];
            file.read_exact(&mut buf)?;
            content.update(&buf);
            ensure!(
                file.metadata()?.modified()? == modified,
                "文件写入中，请稍后重试"
            );
            let etag = match completed.remove(&i) {
                Some(part) if part.matches(&buf) => part.etag,
                _ => self.upload_part(key, &id, i, buf)?,
            };
            out.push_str(&format!(
                "<Part><PartNumber>{i}</PartNumber><ETag>{etag}</ETag></Part>"
            ));
        }
        out.push_str("</CompleteMultipartUpload>");
        let current = path.metadata()?;
        ensure!(
            current.modified()? == modified
                && current.len() == len
                && content.finalize().to_hex().as_str() == hash,
            "文件写入中，请稍后重试"
        );
        let version_id = version(self.send(
            Method::POST,
            key,
            &[("uploadId", &id)],
            Some(out.into()),
            None,
        )?)?;
        db.execute(
            "DELETE FROM multipart_uploads WHERE key=? AND upload_id=?",
            [key, &id],
        )?;
        Ok(version_id)
    }

    fn resume_upload(
        &self,
        db: &Connection,
        key: &str,
        hash: &str,
        len: u64,
        chunk: u64,
    ) -> Result<Option<(String, BTreeMap<u64, Part>)>> {
        let mut stmt = db.prepare_cached(
            "SELECT upload_id, hash=? AND size=? AND chunk=? FROM multipart_uploads WHERE key=?",
        )?;
        let saved = stmt
            .query_row(params![hash, len, chunk, key], |r| {
                Ok((r.get::<_, String>(0)?, r.get::<_, bool>(1)?))
            })
            .optional()?;
        let Some((id, matches)) = saved else {
            return Ok(None);
        };

        if matches {
            match self.list_parts(key, &id) {
                Ok(parts) => return Ok(Some((id, parts))),
                Err(e) if e.is::<NoSuchUpload>() => {}
                Err(e) => return Err(e),
            }
        } else if let Err(e) = self.send(Method::DELETE, key, &[("uploadId", &id)], None, None) {
            if !e.is::<NoSuchUpload>() {
                return Err(e);
            }
        }
        db.execute(
            "DELETE FROM multipart_uploads WHERE key=? AND upload_id=?",
            [key, &id],
        )?;
        Ok(None)
    }

    fn start_upload(
        &self,
        db: &Connection,
        key: &str,
        hash: &str,
        len: u64,
        chunk: u64,
    ) -> Result<String> {
        let init: Info = xml(self.send(
            Method::POST,
            key,
            &[("uploads", "")],
            Some(Vec::new().into()),
            None,
        )?)?;
        let id = init.upload_id;
        ensure!(!id.is_empty(), "未能初始化分片上传");
        db.execute(
            "INSERT INTO multipart_uploads(key,upload_id,hash,size,chunk) VALUES(?,?,?,?,?)",
            params![key, id, hash, len, chunk],
        )?;
        Ok(id)
    }

    fn upload_part(&self, key: &str, id: &str, i: u64, buf: Vec<u8>) -> Result<String> {
        let part = self
            .send(
                Method::PUT,
                key,
                &[("partNumber", &i.to_string()), ("uploadId", id)],
                Some(buf.into()),
                None,
            )
            .with_context(|| format!("分片 {i} 上传中断，重试时自动续传"))?;
        Ok(part
            .headers()
            .get("etag")
            .context("分片缺少 ETag")?
            .to_str()?
            .to_owned())
    }

    // OSS also knows about parts accepted just before a connection was lost.
    fn list_parts(&self, key: &str, id: &str) -> Result<BTreeMap<u64, Part>> {
        let mut parts = BTreeMap::new();
        let mut marker = 0;
        loop {
            let mut query = vec![("uploadId", id)];
            let position = marker.to_string();
            if marker > 0 {
                query.push(("part-number-marker", &position));
            }
            let page: PartsPage = xml(self.send(Method::GET, key, &query, None, None)?)?;
            for part in page.part {
                parts.insert(part.part_number, part);
            }
            if !page.is_truncated {
                return Ok(parts);
            }
            marker = page
                .next_part_number_marker
                .filter(|m| *m > marker)
                .context("OSS 分片分页标记无效")?;
        }
    }
}

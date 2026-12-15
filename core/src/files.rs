use super::*;
use base64::{engine::general_purpose::STANDARD, Engine};
use std::io::Write;

pub(crate) fn digest(path: &Path) -> Result<String> {
    Ok(blake3::Hasher::new()
        .update_reader(fs::File::open(path)?)?
        .finalize()
        .to_hex()
        .to_string())
}
impl Drive {
    pub(crate) fn absent(&self, path: &str) -> Result<()> {
        ensure!(
            self.find(path)?.is_none_or(|n| n.deleted),
            "已有同名项目：{path}"
        );
        Ok(())
    }
    pub(crate) fn folder(&self, path: &str) -> Result<()> {
        let mut n = Node::folder(path);
        n.version = self.cloud.put(&n.key(), vec![])?;
        n.modified = now();
        self.save(&mut n)
    }
    pub(crate) fn upload(&self, path: &str, f: &Path, hash: String) -> Result<Node> {
        let mut n = self
            .find(path)?
            .filter(|n| !n.deleted)
            .unwrap_or_else(|| Node {
                path: path.into(),
                ..Default::default()
            });
        ensure!(!n.folder, "文件夹重名：{path}");
        let before = f.metadata()?;
        n.size = before.len();
        n.hash = hash;
        n.version = self.cloud.upload(&self.db, &n.key(), f, &n.hash)?;
        ensure!(
            before.modified()? == f.metadata()?.modified()?,
            "文件仍在写入，请稍后重试：{path}"
        );
        n.modified = now();
        self.save(&mut n)?;
        Ok(n)
    }
    pub(crate) fn fetch(&self, n: &Node, dest: &Path, overwrite: bool) -> Result<String> {
        let dir = dest.parent().context("下载目录无效")?;
        let mut temp = tempfile::Builder::new()
            .prefix(".yunxia-part-")
            .tempfile_in(dir)?;
        let count = std::io::copy(&mut self.cloud.get(&n.key(), &n.version)?, &mut temp)?;
        temp.flush()?;
        ensure!(count == n.size, "文件大小不一致");
        let hash = digest(temp.path())?;
        ensure!(n.hash.is_empty() || hash == n.hash, "文件内容校验失败");
        if overwrite {
            temp.persist(dest)?;
        } else {
            temp.persist_noclobber(dest)?;
        }
        Ok(hash)
    }
    pub(crate) fn preview(&self, n: &Node) -> Result<Value> {
        preview_content(&n.path, n.size, false, || {
            self.cloud.get(&n.key(), &n.version)
        })
    }
    pub(crate) fn delete_one(&self, n: &mut Node) -> Result<()> {
        if !n.version.is_empty() {
            self.cloud.delete(&n.key())?;
        }
        n.deleted = true;
        n.modified = now();
        self.save(n)
    }
    fn movable(&self, path: &str) -> Result<()> {
        self.live(path)?;
        for (root, _) in mappings(&self.db)? {
            ensure!(
                root != path && !root.starts_with(&format!("{path}/")),
                "请先取消该文件夹及子目录的映射"
            )
        }
        Ok(())
    }
    pub(crate) fn remove_tree(&self, path: &str) -> Result<()> {
        self.movable(path)?;
        for n in self.subtree(path)?.iter_mut().rev() {
            self.delete_one(n)?
        }
        Ok(())
    }
    fn duplicate(&self, n: &Node, dest: &str) -> Result<()> {
        let mut c = n.clone();
        c.path = dest.into();
        c.deleted = false;
        c.modified = now();
        c.version = if n.folder {
            self.cloud.put(&c.key(), vec![])?
        } else if n.size > 1024 * 1024 * 1024 {
            let dir = tempfile::tempdir()?;
            let f = dir.path().join("file");
            let hash = self.fetch(n, &f, false)?;
            self.cloud.upload(&self.db, &c.key(), &f, &hash)?
        } else {
            self.cloud.copy(&n.key(), &c.key(), &n.version)?
        };
        self.save(&mut c)
    }
    pub(crate) fn transfer(&self, path: &str, dest: &str, moving: bool) -> Result<()> {
        if moving {
            self.movable(path)?
        } else {
            self.live(path)?;
        }
        ensure!(!dest.starts_with(&format!("{path}/")), "不能放入自身子目录");
        let mut nodes = self.subtree(path)?;
        for n in &nodes {
            let dst = format!("{dest}{}", &n.path[path.len()..]);
            self.absent(&dst)?;
            self.duplicate(n, &dst)?;
        }
        if moving {
            for n in nodes.iter_mut().rev() {
                self.delete_one(n)?
            }
            notes::relink(&self.db, path, dest)?;
        }
        Ok(())
    }
    pub(crate) fn versions(&self, path: &str) -> Result<Value> {
        let key = format!("files/{path}");
        let mut all = vec![];
        self.cloud.versions(&key, |o| {
            if o.key == key {
                all.push(json!({"id":o.version_id,"modified":o.last_modified,"size":o.size}))
            }
            Ok(())
        })?;
        Ok(Value::Array(all))
    }
    pub(crate) fn restore(&self, path: &str, id: Option<&str>) -> Result<()> {
        let mut n = self.find(path)?.context("记录不存在")?;
        ensure!(!n.folder, "请选择文件");
        if let Some(id) = id {
            let versions = self.versions(path)?;
            let item = versions
                .as_array()
                .unwrap()
                .iter()
                .find(|v| v["id"] == id)
                .context("找不到指定版本")?;
            n.version = id.into();
            n.size = item["size"].as_u64().unwrap();
            n.hash.clear();
        } else {
            ensure!(n.deleted, "已恢复")
        }
        let mut p = String::new();
        for part in parent(path).split('/').filter(|x| !x.is_empty()) {
            p = join(&p, part);
            if let Ok(old) = self.live(&p) {
                ensure!(old.folder, "上级目录已被文件占用")
            } else {
                self.folder(&p)?
            }
        }
        self.duplicate(&n, path)
    }
    pub(crate) fn rescan(&self) -> Result<()> {
        let tx = self.db.unchecked_transaction()?;
        tx.execute_batch("CREATE TEMP TABLE seen(path TEXT PRIMARY KEY)")?;
        self.cloud.versions("files/", |o| {
            if !o.is_latest {
                return Ok(());
            }
            let raw = o.key.strip_prefix("files/").context("无效对象前缀")?;
            if raw.is_empty() {
                return Ok(());
            }
            let path = raw.trim_end_matches('/');
            valid(path)?;
            let is_dir = raw.ends_with('/');
            let mut n = self.find(path)?.unwrap_or_else(|| Node {
                path: path.into(),
                folder: is_dir,
                ..Default::default()
            });
            ensure!(n.folder == is_dir || n.deleted, "同名文件和目录：{path}");
            if n.version != o.version_id || n.deleted {
                n.folder = is_dir;
                n.modified = o.last_modified;
                n.size = o.size;
                n.hash.clear();
                n.deleted = false;
                n.version = o.version_id;
                self.save(&mut n)?;
            }
            let mut k = path;
            while !k.is_empty() {
                if tx.execute("INSERT OR IGNORE INTO seen VALUES(?)", [k])? == 0 {
                    break;
                }
                if k != path {
                    if let Ok(a) = self.live(k) {
                        ensure!(a.folder, "同名文件和目录：{k}")
                    } else {
                        self.save(&mut Node::folder(k))?
                    }
                }
                k = parent(k)
            }
            Ok(())
        })?;
        let mut q = tx.prepare(
            "SELECT body FROM nodes WHERE deleted=0 AND path NOT IN (SELECT path FROM seen)",
        )?;
        let missing = q
            .query_map([], |r| r.get::<_, String>(0))?
            .collect::<rusqlite::Result<Vec<_>>>()?;
        drop(q);
        for row in missing {
            let mut n: Node = serde_json::from_str(&row)?;
            n.deleted = true;
            n.modified = now();
            self.save(&mut n)?
        }
        tx.execute_batch("DROP TABLE seen")?;
        tx.commit()?;
        Ok(())
    }
}

pub(crate) fn preview_content<R: Read>(
    path: &str,
    size: u64,
    local: bool,
    open: impl FnOnce() -> Result<R>,
) -> Result<Value> {
    let ext = name(path).rsplit('.').next().unwrap().to_lowercase();
    let (kind, mime) = match ext.as_str() {
        "png" => ("image", "image/png"),
        "jpeg" | "jpg" => ("image", "image/jpeg"),
        "gif" => ("image", "image/gif"),
        "webp" => ("image", "image/webp"),
        "bmp" => ("image", "image/bmp"),
        "pdf" => ("pdf", "application/pdf"),
        "txt" | "md" | "log" | "csv" | "tsv" | "json" | "toml" | "xml" | "html" | "yml"
        | "yaml" | "ini" | "css" | "rs" | "js" | "py" | "ts" | "go" | "java" | "cpp" | "c"
        | "h" | "vue" => ("text", ""),
        _ if local => ("text", ""),
        _ => bail!("此格式请下载后查看"),
    };
    ensure!(
        size <= if kind == "text" { 2 << 20 } else { 24 << 20 },
        "{}",
        if local {
            "文件过大，请在本机打开"
        } else {
            "文件过大，请下载后查看"
        }
    );
    let mut buf = vec![];
    open()?.take(size).read_to_end(&mut buf)?;
    let data = if kind == "text" {
        ensure!(!local || !buf.contains(&0), "二进制文件请在本机打开");
        String::from_utf8(buf).context("仅支持 UTF-8 文本")?
    } else {
        format!("data:{mime};base64,{}", STANDARD.encode(buf))
    };
    Ok(json!({"kind":kind,"data":data}))
}

use super::*;
use chrono::{DateTime, Utc};

// Read the working tree independently of remote Git operations and the OSS index.
pub fn browse(file: &Path, p: &Value) -> Result<Value> {
    let db = Connection::open_with_flags(file, rusqlite::OpenFlags::SQLITE_OPEN_READ_ONLY)?;
    let root = s(p, "path");
    let trusted = project_trust(&db, root)?;
    let op = s(p, "op");
    if op == "isTrusted" {
        return Ok(json!(trusted));
    }
    ensure!(trusted, "请先确认信任此项目");
    let relative = s(p, "relative");
    let path = project_path(root, relative)?;
    match op {
        "projectList" => directory(&path, relative, p),
        "projectPreview" => {
            let meta = path.metadata()?;
            ensure!(meta.is_file(), "请选择项目文件");
            files::preview_content(relative, meta.len(), true, || Ok(fs::File::open(path)?))
        }
        _ => bail!("未知项目操作"),
    }
}

pub(super) fn is_link(meta: &fs::Metadata) -> bool {
    #[cfg(windows)]
    {
        use std::os::windows::fs::MetadataExt;
        meta.file_attributes() & 0x400 != 0
    }
    #[cfg(not(windows))]
    meta.is_symlink()
}

pub(super) fn project_path(root: &str, relative: &str) -> Result<PathBuf> {
    let mut path = PathBuf::from(root);
    if !relative.is_empty() {
        #[cfg(not(target_os = "macos"))]
        valid(relative)?;
        for part in relative.split('/') {
            #[cfg(target_os = "macos")]
            ensure!(!matches!(part, "" | "." | ".."), "无效的项目相对路径");
            ensure!(
                !part.eq_ignore_ascii_case(".git"),
                "不支持浏览 Git 内部目录"
            );
            path.push(part);
            ensure!(!is_link(&path.symlink_metadata()?), "不支持浏览项目链接");
        }
    }
    Ok(path)
}

fn directory(path: &Path, relative: &str, p: &Value) -> Result<Value> {
    let query = s(p, "query").trim().to_lowercase();
    let sort = s(p, "sort");
    let desc = p["desc"] == true;
    let mut entries = Vec::new();
    for item in fs::read_dir(path).context("无法读取项目目录")? {
        let item = item?;
        let Ok(name) = item.file_name().into_string() else {
            continue;
        };
        let key = name.to_lowercase();
        if key == ".git" || !key.contains(&query) {
            continue;
        }
        let meta = item.metadata()?;
        if is_link(&meta) || !(meta.is_file() || meta.is_dir()) {
            continue;
        }
        entries.push((name, key, meta));
    }
    entries.sort_unstable_by(|(a, ak, am), (b, bk, bm)| {
        let by = match sort {
            "size" => am.len().cmp(&bm.len()),
            "modified" => am.modified().ok().cmp(&bm.modified().ok()),
            "type" if am.is_dir() => std::cmp::Ordering::Equal,
            "type" => Path::new(ak).extension().cmp(&Path::new(bk).extension()),
            _ => ak.cmp(bk),
        };
        bm.is_dir()
            .cmp(&am.is_dir())
            .then(if desc { by.reverse() } else { by })
            .then_with(|| ak.cmp(bk))
            .then_with(|| a.cmp(b))
    });
    let total = entries.len();
    let limit = p["limit"].as_u64().unwrap_or(200).clamp(1, 500) as usize;
    let reveal = s(p, "reveal");
    let offset = if reveal.is_empty() {
        p["offset"].as_u64().unwrap_or(0) as usize
    } else {
        entries
            .iter()
            .position(|(n, _, _)| join(relative, n) == reveal)
            .unwrap_or(0)
            / limit
            * limit
    };
    let items = entries
        .into_iter()
        .skip(offset)
        .take(limit)
        .map(|(name, _, meta)| {
            let modified = meta
                .modified()
                .map(|t| DateTime::<Utc>::from(t).to_rfc3339())
                .unwrap_or_default();
            json!({
                "path":join(relative,&name),"name":name,"folder":meta.is_dir(),
                "size":if meta.is_dir() { 0 } else { meta.len() },"modified":modified,
                "color":"","icon":"","tags":[],"local":true,"mapped":false,
                "localOnly":true,"syncStatus":""
            })
        })
        .collect::<Vec<_>>();
    Ok(json!({"items":items,"total":total,"offset":offset}))
}

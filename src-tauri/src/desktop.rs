use crate::credentials::protect;
use anyhow::{ensure, Context, Result};
use notify::{RecursiveMode, Watcher};
use serde_json::{json, Value};
use std::{
    fs,
    path::{Path, PathBuf},
    sync::{
        atomic::{AtomicBool, Ordering},
        Arc, Mutex,
    },
    time::{Duration, Instant},
};
use tauri::{
    menu::{Menu, MenuItem},
    tray::{MouseButton, MouseButtonState, TrayIconBuilder, TrayIconEvent},
    AppHandle, Emitter, Manager, WebviewWindow,
};
use yunxia_core::{git::Repositories, Drive, Oss};

#[derive(Default)]
struct DroppedItems {
    id: u64,
    files: Vec<PathBuf>,
    folders: Vec<PathBuf>,
}

struct Client {
    file: PathBuf,
    drive: Mutex<Option<Drive>>,
    current: Arc<Mutex<PathBuf>>,
    primary: PathBuf,
    git_roots: Arc<Mutex<Vec<PathBuf>>>,
    selected: Mutex<Option<PathBuf>>,
    dropped: Mutex<DroppedItems>,
    config: Mutex<Value>,
    status: Mutex<String>,
    note_error: Mutex<String>,
    busy: AtomicBool,
    dirty: Arc<AtomicBool>,
    refresh: AtomicBool,
}
type Shared = Arc<Client>;
#[cfg(windows)]
fn is_drive(path: &Path) -> bool {
    path.is_absolute()
        && path.parent().is_none()
        && matches!(path.components().next(),Some(std::path::Component::Prefix(p)) if matches!(p.kind(),std::path::Prefix::Disk(_)))
}
#[cfg(target_os = "macos")]
fn is_drive(path: &Path) -> bool {
    path == Path::new("/") || path.parent() == Some(Path::new("/Volumes"))
}

fn open_target(target: &str) -> Result<()> {
    #[cfg(windows)]
    std::process::Command::new("explorer.exe").arg(target).spawn()?;
    #[cfg(target_os = "macos")]
    ensure!(
        std::process::Command::new("/usr/bin/open").arg(target).status()?.success(),
        "无法打开 {target}"
    );
    Ok(())
}

impl Client {
    fn new(file: PathBuf, primary: PathBuf, current: Arc<Mutex<PathBuf>>) -> Result<Shared> {
        yunxia_core::open(&file)?;
        let mut status = "尚未连接 OSS".to_string();
        let mut drive = None;
        let mut config = json!({"bucket":"","region":"","endpoint":"","keyId":""});
        let key = file.with_extension("bin");
        if key.exists() {
            let result = (|| -> Result<Drive> {
                let bytes = protect(&mut fs::read(key)?, false)?;
                let cloud = Oss::new(serde_json::from_slice(&bytes)?)?;
                Drive::new(&file, cloud)
            })();
            match result {
                Ok(d) => {
                    config = serde_json::to_value(d.config())?;
                    drive = Some(d);
                    status = "正在读取变更…".into()
                }
                Err(_) => status = "读取本机凭据失败，请重新连接".into(),
            }
        }
        Ok(Arc::new(Client {
            primary,
            current,
            git_roots: Arc::default(),
            file,
            drive: Mutex::new(drive),
            selected: Mutex::new(None),
            dropped: Mutex::default(),
            config: Mutex::new(config),
            status: Mutex::new(status),
            note_error: Mutex::default(),
            busy: false.into(),
            dirty: Arc::new(true.into()),
            refresh: true.into(),
        }))
    }
    fn message(&self, app: &AppHandle, msg: String) {
        *self.status.lock().unwrap() = msg.clone();
        if self.file == *self.current.lock().unwrap() {
            let _ = app.emit("status", msg);
        }
    }
    fn state(&self) -> Result<Value> {
        let mut v = yunxia_core::read_index(&self.file, "state", &Value::Null)?;
        let config = self.config.lock().unwrap().clone();
        v["connected"] = json!(config["bucket"] != "");
        v["config"] = config;
        v["busy"] = json!(self.busy.load(Ordering::Relaxed));
        v["status"] = json!(self.status.lock().unwrap().clone());
        Ok(v)
    }
    fn connect(&self, drive: &mut Option<Drive>, p: Value) -> Result<Value> {
        let cloud = Oss::new(serde_json::from_value(p.clone())?)?;
        let db = yunxia_core::open(&self.file)?;
        let old: String = db.query_row(
            "SELECT coalesce((SELECT val FROM settings WHERE id='bucket'),'')",
            [],
            |r| r.get(0),
        )?;
        ensure!(
            old.is_empty() || old == cloud.cfg.bucket,
            "当前本地索引已绑定其他 Bucket"
        );
        cloud.check()?;
        let new = Drive::new(&self.file, cloud)?;
        new.pull()?;
        let bytes = protect(&mut serde_json::to_vec(&p)?, true)?;
        db.execute(
            "INSERT OR REPLACE INTO settings VALUES('bucket',?)",
            [&new.config().bucket],
        )?;
        fs::write(self.file.with_extension("bin"), bytes)?;
        *self.config.lock().unwrap() = serde_json::to_value(new.config())?;
        *drive = Some(new);
        Ok(json!(true))
    }
    // Keep native paths on this bucket's client. WebView requests reference the drop by ID.
    fn stage_drop(&self, paths: Vec<PathBuf>) -> Result<Value> {
        ensure!(!paths.is_empty(), "请拖入文件、文件夹或磁盘");
        let mut batch = DroppedItems::default();
        for path in paths {
            let meta = path
                .metadata()
                .with_context(|| format!("无法读取 {}", path.display()))?;
            if meta.is_dir() {
                batch.folders.push(path);
            } else if meta.is_file() {
                batch.files.push(path);
            } else {
                anyhow::bail!("不支持拖入 {}", path.display());
            }
        }
        let mut dropped = self.dropped.lock().unwrap();
        batch.id = dropped.id + 1;
        let info =
            json!({"dropId":batch.id, "files":batch.files.len(), "folders":batch.folders.len()});
        *dropped = batch;
        Ok(info)
    }
    fn drop_batch(&self, p: &Value) -> Result<std::sync::MutexGuard<'_, DroppedItems>> {
        let batch = self.dropped.lock().unwrap();
        ensure!(
            p["dropId"].as_u64() == Some(batch.id),
            "拖入内容已更新，请重新拖入"
        );
        Ok(batch)
    }
    fn select_folder(&self, dir: PathBuf) -> Result<Value> {
        ensure!(dir.is_dir(), "请选择文件夹或磁盘");
        #[cfg(target_os = "macos")]
        let dir = fs::canonicalize(dir)?;
        let local = dir.to_str().context("无法读取本地路径")?;
        let drive = is_drive(&dir);
        let name = if drive {
            #[cfg(windows)]
            let label = format!("{}盘", local[..1].to_ascii_uppercase());
            #[cfg(target_os = "macos")]
            let label = local.rsplit('/').next().filter(|n| !n.is_empty()).unwrap_or("启动磁盘").to_owned();
            label
        } else {
            #[cfg(target_os = "macos")]
            ensure!(local != "/Volumes", "请选择具体的磁盘或文件夹");
            ensure!(
                !self.primary.starts_with(&dir) || (cfg!(windows) && self.file.starts_with(&dir)),
                "该目录包含云匣自己的数据库，请另选目录"
            );
            dir.file_name()
                .and_then(|n| n.to_str())
                .context("请选择本机磁盘或文件夹")?
                .to_owned()
        };
        let selection = json!({"local":local,"name":name,"isDrive":drive});
        *self.selected.lock().unwrap() = Some(dir);
        Ok(selection)
    }
    fn selected_dir(&self, p: &Value) -> Result<PathBuf> {
        let dir = self
            .selected
            .lock()
            .unwrap()
            .clone()
            .context("请先选择本机目录")?;
        ensure!(
            p["local"].as_str() == dir.to_str() && dir.is_dir(),
            "目录已变化，请重新选择"
        );
        Ok(dir)
    }
    fn drive_folders(&self, root: &Path) -> Result<Vec<(String, &'static str)>> {
        ensure!(is_drive(root), "请选择本机磁盘");
        let mapped = yunxia_core::mapped_roots(&self.file)?;
        #[cfg(windows)]
        let windows = std::env::var_os("SystemRoot").map(PathBuf::from);
        let mut list = Vec::new();
        for entry in fs::read_dir(root).context("无法读取此磁盘")? {
            let entry = entry?;
            let Ok(metadata) = entry.metadata() else {
                continue;
            };
            let Some(name) = entry.file_name().to_str().map(str::to_owned) else {
                continue;
            };
            let path = entry.path();
            let Some(local) = path.to_str() else { continue };
            #[cfg(windows)]
            let (link, system) = {
                use std::os::windows::fs::MetadataExt;
                const DIRECTORY: u32 = 0x10;
                const REPARSE_POINT: u32 = 0x400;
                const SYSTEM: u32 = 0x4;
                let attrs = metadata.file_attributes();
                if attrs & DIRECTORY == 0 {
                    continue;
                }
                let system = attrs & SYSTEM != 0
                    || matches!(
                        name.to_ascii_lowercase().as_str(),
                        "$recycle.bin" | "system volume information" | "recovery" | "windowsapps" | "wpsystem"
                    )
                    || windows.as_deref() == Some(&path);
                (attrs & REPARSE_POINT != 0, system)
            };
            #[cfg(target_os = "macos")]
            let (link, system) = {
                if !metadata.is_dir() && !metadata.is_symlink() {
                    continue;
                }
                let system = name.starts_with('.') || matches!(
                    local,
                    "/Applications" | "/System" | "/Library" | "/Volumes" | "/private"
                        | "/bin" | "/sbin" | "/usr" | "/dev" | "/cores" | "/opt"
                );
                (metadata.is_symlink(), system)
            };
            let reason = if link {
                "目录链接"
            } else if system {
                "系统保留"
            } else if self.primary.starts_with(&path) || self.file.starts_with(&path) {
                "包含云匣数据"
            } else if mapped.iter().any(|m| yunxia_core::local_overlap(m, local)) {
                "已有映射或子目录已映射"
            } else if fs::read_dir(&path).is_err() {
                "无法读取"
            } else {
                ""
            };
            list.push((name, reason));
        }
        list.sort_by_cached_key(|(name, _)| name.to_lowercase());
        Ok(list)
    }
    fn map_dirs(&self, p: &Value) -> Result<Vec<PathBuf>> {
        let root = self.selected_dir(p)?;
        if !is_drive(&root) {
            ensure!(!p["folders"].is_array(), "请重新选择同步目录");
            return Ok(vec![root]);
        }
        let names: Vec<String> =
            serde_json::from_value(p["folders"].clone()).context("请勾选盘内文件夹")?;
        ensure!(!names.is_empty(), "请至少勾选一个文件夹");
        let mut candidates = self
            .drive_folders(&root)?
            .into_iter()
            .collect::<std::collections::HashMap<_, _>>();
        let mut dirs = Vec::new();
        for name in names {
            let reason = candidates
                .remove(&name)
                .context("盘内目录已变化，请重新选择")?;
            ensure!(reason.is_empty(), "「{name}」不可选：{reason}");
            dirs.push(root.join(name));
        }
        Ok(dirs)
    }
    fn sync(&self, app: &AppHandle, d: &Drive, scan: bool) -> Result<bool> {
        let result = d.sync(scan, |message| {
            self.message(app, message.to_string());
            let _ = app.emit("changed", ());
        });
        if scan || matches!(result, Ok(true)) {
            self.refresh_git_roots(app, d)?;
        }
        result
    }
    fn refresh_git_roots(&self, app: &AppHandle, d: &Drive) -> Result<()> {
        let roots = d.git_roots()?;
        let mut known = self.git_roots.lock().unwrap();
        if roots != *known {
            if self.primary != self.file {
                yunxia_core::git::include_roots(&self.primary, &roots)?;
            }
            *known = roots;
            let _ = app.emit("git-changed", ());
        }
        Ok(())
    }
    fn command(&self, app: &AppHandle, m: &str, p: Value, others: &[String]) -> Result<Value> {
        let path = p["path"].as_str().unwrap_or_default();
        match m {
            "state" => return self.state(),
            "list" | "trash" | "folders" => return yunxia_core::read_index(&self.file, m, &p),
            "driveFolders" => {
                let root = self.selected_dir(&p)?;
                let mut list = self.drive_folders(&root)?;
                for (name, reason) in &mut list {
                    if others.iter().any(|other| {
                        yunxia_core::local_overlap(
                            other,
                            &root.join(name.as_str()).to_string_lossy(),
                        )
                    }) {
                        *reason = "其他存储桶已映射";
                    }
                }
                return Ok(Value::Array(
                    list.into_iter()
                        .map(|(name, reason)| json!({"name":name,"reason":reason}))
                        .collect(),
                ));
            }
            "dropFolder" => {
                let index = p["index"].as_u64().context("请选择拖入的文件夹")? as usize;
                let dir = self
                    .drop_batch(&p)?
                    .folders
                    .get(index)
                    .context("拖入的目录不存在")?
                    .clone();
                return self.select_folder(dir);
            }
            "pickLocal" => {
                return match rfd::FileDialog::new()
                    .set_title("选择本机文件夹或磁盘")
                    .pick_folder()
                {
                    Some(dir) => self.select_folder(dir),
                    None => Ok(Value::Null),
                }
            }
            "openLocal" => {
                let lock = self.drive.lock().unwrap();
                let folder = lock.as_ref().context("请先连接")?.local(path)?;
                ensure!(Path::new(&folder).is_dir(), "本地文件夹不存在");
                open_target(&folder)?;
                return Ok(json!(true));
            }
            _ => {}
        }
        let dialog = rfd::FileDialog::new();
        let files = match m {
            "map" => {
                let dirs = self.map_dirs(&p)?;
                for dir in &dirs {
                    ensure!(
                        !others
                            .iter()
                            .any(|other| yunxia_core::local_overlap(other, &dir.to_string_lossy())),
                        "目录与其他存储桶的映射重叠"
                    );
                }
                Some(dirs)
            }
            "upload" if p.get("dropId").is_some() => {
                let files = std::mem::take(&mut self.drop_batch(&p)?.files);
                ensure!(!files.is_empty(), "没有待上传的文件，请重新拖入");
                Some(files)
            }
            "upload" => dialog.set_title("上传文件").pick_files(),
            "download" => dialog
                .set_file_name(path.rsplit('/').next().unwrap())
                .save_file()
                .map(|f| vec![f]),
            _ => Some(vec![]),
        };
        let Some(files) = files else {
            return Ok(json!(false));
        };
        let mut lock = self.drive.lock().unwrap();
        self.busy.store(true, Ordering::Relaxed);
        self.message(
            app,
            match m {
                "rescan" => "正在重扫云端…",
                "upload" => "正在上传…",
                "download" => "正在下载…",
                "sync" => "正在同步…",
                "connect" => "正在连接…",
                "map" => "正在建立目录清单…",
                _ => "处理中…",
            }
            .into(),
        );
        let result = if m == "connect" {
            self.connect(&mut lock, p)
        } else {
            lock.as_ref().context("请先在设置中连接 OSS").and_then(|d| {
                if m == "sync" {
                    self.sync(app, d, true).map(|_| json!(true))
                } else {
                    let result = d.run(m, &p, &files)?;
                    if m == "map" {
                        self.refresh_git_roots(app, d)?;
                    }
                    Ok(result)
                }
            })
        };
        if result.is_ok() && matches!(m, "rename" | "move") {
            let _ = app.emit("notes-changed", self.bucket());
        }
        if result.is_ok() && m == "map" {
            *self.selected.lock().unwrap() = None;
        }
        if matches!(m, "map" | "unmap" | "connect") {
            self.refresh.store(true, Ordering::Release)
        }
        if !matches!(m, "preview" | "download" | "versions" | "sync") {
            self.dirty.store(true, Ordering::Release)
        }
        self.busy.store(false, Ordering::Relaxed);
        self.message(
            app,
            match &result {
                Ok(_) => {
                    if m == "sync" {
                        "同步完成".into()
                    } else {
                        "就绪".into()
                    }
                }
                Err(e) => format!("{e:#}"),
            },
        );
        if m != "versions" {
            let _ = app.emit("changed", ());
        }
        result
    }
}
impl Client {
    fn bucket(&self) -> String {
        self.config.lock().unwrap()["bucket"]
            .as_str()
            .unwrap_or_default()
            .into()
    }
}
struct Hub {
    primary: PathBuf,
    current: Arc<Mutex<PathBuf>>,
    stores: Mutex<Vec<Shared>>,
    repos: Mutex<Repositories>,
    search: Mutex<Option<yunxia_core::git::SearchIndex>>,
    changes: Mutex<()>,
}
impl Hub {
    fn new(dir: PathBuf) -> Result<Arc<Self>> {
        fs::create_dir_all(dir.join("stores"))?;
        #[cfg(target_os = "macos")]
        let dir = dir.canonicalize()?;
        let primary = dir.join("library.sqlite");
        let extra = dir.join("stores");
        let current = Arc::new(Mutex::new(primary.clone()));
        let first = Client::new(primary.clone(), primary.clone(), current.clone())?;
        let mut stores = vec![first];
        for file in fs::read_dir(extra)? {
            let file = file?.path();
            if file.extension().is_some_and(|x| x == "bin") {
                stores.push(Client::new(
                    file.with_extension("sqlite"),
                    primary.clone(),
                    current.clone(),
                )?);
            }
        }
        let active = fs::read_to_string(dir.join("selected-bucket")).unwrap_or_default();
        if let Some(c) = stores.iter().find(|c| c.bucket() == active) {
            *current.lock().unwrap() = c.file.clone();
        }
        Ok(Arc::new(Self {
            repos: Mutex::new(Repositories::new(&primary, protect)?),
            search: Mutex::new(None),
            primary,
            current,
            stores: Mutex::new(stores),
            changes: Mutex::new(()),
        }))
    }
    fn clients(&self) -> Vec<Shared> {
        self.stores.lock().unwrap().clone()
    }
    fn by_bucket(&self, bucket: &str) -> Result<Shared> {
        self.clients()
            .into_iter()
            .find(|c| c.bucket() == bucket)
            .context("找不到此 OSS 存储桶")
    }
    fn active(&self) -> Result<Shared> {
        let path = self.current.lock().unwrap().clone();
        self.clients()
            .into_iter()
            .find(|c| c.file == path)
            .context("当前存储桶不可用")
    }
    fn select(&self, client: &Shared) -> Result<Value> {
        fs::write(
            self.primary.with_file_name("selected-bucket"),
            client.bucket(),
        )?;
        *self.current.lock().unwrap() = client.file.clone();
        Ok(json!(true))
    }
    fn start(app: &AppHandle, client: Shared) {
        let app = app.clone();
        std::thread::spawn(move || background(app, client));
    }
    fn connect(&self, app: &AppHandle, p: Value) -> Result<Value> {
        let bucket = p["bucket"].as_str().unwrap_or_default().trim();
        ensure!(
            !bucket.is_empty()
                && bucket
                    .bytes()
                    .all(|c| c.is_ascii_lowercase() || c.is_ascii_digit() || c == b'-'),
            "Bucket 名称无效"
        );
        let all = self.clients();
        let existing = all.iter().find(|c| c.bucket() == bucket).or_else(|| {
            all.iter()
                .find(|c| c.file == self.primary && c.bucket().is_empty())
        });
        let client = match existing {
            Some(c) => c.clone(),
            None => Client::new(
                self.primary
                    .with_file_name("stores")
                    .join(format!("oss-{bucket}.sqlite")),
                self.primary.clone(),
                self.current.clone(),
            )?,
        };
        client.command(app, "connect", p, &[])?;
        if existing.is_none() {
            self.stores.lock().unwrap().push(client.clone());
            Self::start(app, client.clone());
        }
        let result = self.select(&client)?;
        self.restore_on_connect(app, client);
        Ok(result)
    }
    fn restore_on_connect(&self, app: &AppHandle, client: Shared) {
        if client.bucket().is_empty() {
            return;
        }
        if let Err(e) = self.restore_accounts(app, vec![client.clone()]) {
            client.message(app, format!("凭据恢复失败：{e:#}"));
        }
    }
    fn restore_accounts(&self, app: &AppHandle, clients: Vec<Shared>) -> Result<Value> {
        let mut restored = 0;
        let mut skipped = 0;
        let mut errors = Vec::new();
        for client in clients {
            let bucket = client.bucket();
            if bucket.is_empty() {
                continue;
            }
            let store = client.drive.lock().unwrap().as_ref().map(Drive::draft_store);
            let result = store.context("存储桶未连接")
                .and_then(|cloud| self.repos.lock().unwrap().restore_accounts(cloud));
            match result {
                Ok((count, conflicts)) => {
                    restored += count;
                    skipped += conflicts;
                }
                Err(e) => errors.push(format!("{bucket}：{e:#}")),
            }
        }
        let _ = app.emit("git-changed", ());
        ensure!(errors.is_empty(), "{}", errors.join("；"));
        Ok(json!(format!("已恢复 {restored} 个账户，跳过 {skipped} 个已在其他位置配置的账户")))
    }
    fn command(&self, window: &WebviewWindow, m: &str, p: Value) -> Result<Value> {
        let app = window.app_handle();
        let _guard = matches!(m, "connect" | "selectStore" | "map" | "unmap")
            .then(|| self.changes.lock().unwrap());
        match m {
            "fileTypes" => return crate::file_types::lookup(&p),
            "git"
                if p["op"] == "projectList"
                    && p["query"].as_str().is_some_and(|q| !q.trim().is_empty()) =>
            {
                return self.search_files(&self.active()?.file, &p);
            }
            "git" if p["op"] == "restoreAccounts" => return self.restore_accounts(app, self.clients()),
            "git" => return self.git(&p),
            "notes" => return self.notes(window, &p),
            "connect" => return self.connect(app, p),
            "selectStore" => {
                return self.select(&self.by_bucket(p["bucket"].as_str().context("请选择存储桶")?)?)
            }
            _ => {}
        }
        let active = self.active()?;
        if let Some(id) = p["storeId"].as_str() {
            ensure!(id == active.bucket(), "已切换存储桶，请刷新后操作");
        }
        if m == "list"
            && p["scope"] == "all"
            && p["query"].as_str().is_some_and(|q| !q.trim().is_empty())
        {
            return self.search_files(&active.file, &p);
        }
        let mut others = vec![];
        if m == "state" {
            let mut state = active.state()?;
            let mut stores = vec![];
            for client in self.clients() {
                let bucket = client.bucket();
                if bucket.is_empty() {
                    continue;
                }
                let mappings = yunxia_core::mapped_roots(&client.file)?.len();
                stores.push(json!({"bucket":bucket,"mappings":mappings,"region":client.config.lock().unwrap()["region"],
                "status":client.status.lock().unwrap().as_str(),"busy":client.busy.load(Ordering::Relaxed)}));
            }
            state["stores"] = json!(stores);
            return Ok(state);
        }
        if matches!(m, "map" | "driveFolders") {
            for client in self.clients() {
                if client.file != active.file {
                    others.extend(yunxia_core::mapped_roots(&client.file)?)
                }
            }
        }
        active.command(app, m, p, &others)
    }
    fn search_files(&self, file: &Path, p: &Value) -> Result<Value> {
        yunxia_core::git::SearchIndex::query(
            &mut self.search.lock().unwrap(),
            file,
            &self.primary,
            p,
        )
    }

    fn notes(&self, window: &WebviewWindow, p: &Value) -> Result<Value> {
        let app = window.app_handle();
        let op = p["op"].as_str().unwrap_or_default();
        if op == "finishQuick" {
            if let Some(w) = app.get_webview_window("quick") {
                w.destroy()?;
            }
            return Ok(json!(true));
        }
        let bucket = p["storeId"]
            .as_str()
            .filter(|v| !v.is_empty())
            .context("请先连接存储桶")?;
        // The quick window may still be writing to the bucket it opened with.
        let client = self.by_bucket(bucket)?;
        let mut value = yunxia_core::notes::command(&client.file, &self.primary, p, || {
            let drive = client.drive.lock().unwrap();
            Ok(drive.as_ref().context("请先连接 OSS")?.draft_store())
        })?;
        if op == "list" {
            value["error"] = json!(client.note_error.lock().unwrap().as_str());
            value["shortcut"] = json!(crate::quick_note::REGISTERED.load(Ordering::Acquire));
        }
        // The main editor applies the returned revision directly. Only invalidate its
        // list for another window or a change affecting other revisions.
        if matches!(op, "resolve" | "restore")
            || (op == "save"
                && (window.label() == "quick"
                    || value["deleted"] == true
                    || value["conflict"] == true))
        {
            let _ = app.emit("notes-changed", bucket);
        }
        Ok(value)
    }

    fn git(&self, p: &Value) -> Result<Value> {
        let op = p["op"].as_str().unwrap_or_default();
        if matches!(op, "isTrusted" | "projectList" | "projectPreview") {
            return yunxia_core::git::browse(&self.primary, p);
        }
        if op == "pickKey" {
            let key = rfd::FileDialog::new()
                .set_title("选择本机 SSH 私钥")
                .pick_file();
            self.repos.lock().unwrap().select_key(key.clone());
            return Ok(json!(key.unwrap_or_default().to_string_lossy()));
        }
        let dir = match op {
            "add" => rfd::FileDialog::new()
                .set_title("选择 Git 项目根目录")
                .pick_folder(),
            "clone" => rfd::FileDialog::new()
                .set_title("选择克隆到的父目录")
                .pick_folder(),
            _ => None,
        };
        let active = self.active()?.bucket();
        let mut buckets = self
            .clients()
            .iter()
            .map(|c| c.bucket())
            .filter(|b| !b.is_empty())
            .collect::<Vec<_>>();
        buckets.sort_by_key(|bucket| bucket != &active);
        let draft_store = |bucket: &str| {
            let client = self.by_bucket(bucket)?;
            let drive = client.drive.lock().unwrap();
            Ok(drive
                .as_ref()
                .context("该账户指定的 OSS 暂不可用")?
                .draft_store())
        };
        if op == "otherDrafts" {
            let sources = self.repos.lock().unwrap().draft_sources()?;
            return sources.other_drafts(draft_store);
        }
        let result =
            self.repos
                .lock()
                .unwrap()
                .command(p, dir.as_deref(), &buckets, draft_store)?;
        let target = result.as_str().unwrap_or_default();
        match op {
            "web" | "open" => open_target(target)?,
            #[cfg(target_os = "macos")]
            "code" => {
                let status = std::process::Command::new("/usr/bin/open")
                    .args(["-b", "com.microsoft.VSCode", target])
                    .status()?;
                ensure!(status.success(), "无法使用 VS Code 打开项目，请确认已安装");
            }
            #[cfg(windows)]
            "code" => {
                let code = ["LOCALAPPDATA", "ProgramFiles"]
                    .iter()
                    .filter_map(std::env::var_os)
                    .map(PathBuf::from)
                    .flat_map(|root| {
                        [
                            root.join("Programs/Microsoft VS Code/Code.exe"),
                            root.join("Microsoft VS Code/Code.exe"),
                        ]
                    })
                    .find(|path| path.is_file())
                    .context("未找到 VS Code，请先安装")?;
                std::process::Command::new(code).arg(target).spawn()?;
            }
            _ => return Ok(result),
        }
        Ok(json!("已打开"))
    }
}
#[tauri::command]
async fn rpc(
    window: WebviewWindow,
    state: tauri::State<'_, Arc<Hub>>,
    method: String,
    params: Value,
) -> Result<Value, String> {
    let client = state.inner().clone();
    tauri::async_runtime::spawn_blocking(move || {
        client
            .command(&window, &method, params)
            .map_err(|e| format!("{e:#}"))
    })
    .await
    .map_err(|e| e.to_string())?
}

fn background(app: AppHandle, client: Shared) {
    let mut watcher = None;
    let mut next = Instant::now();
    let mut full = next;
    let mut notes_retry = next;
    let mut retry = false;
    loop {
        std::thread::sleep(Duration::from_secs(2));
        let Ok(lock) = client.drive.try_lock() else {
            continue;
        };
        let Some(d) = lock.as_ref() else { continue };
        if Instant::now() >= notes_retry {
            let result = d.sync_notes();
            let mut error = client.note_error.lock().unwrap();
            let prev = error.clone();
            let updated = match result {
                Ok(changed) => {
                    error.clear();
                    changed
                }
                Err(err) => {
                    *error = format!("{err:#}");
                    notes_retry = Instant::now() + Duration::from_secs(30);
                    false
                }
            };
            if updated || prev != *error {
                let _ = app.emit("notes-changed", client.bucket());
            }
        }
        let refresh = client.refresh.swap(false, Ordering::Acquire);
        if refresh {
            let flag = client.dirty.clone();
            let git_roots = client.git_roots.clone();
            let watch = (|| -> Result<_> {
                let mut w =
                    notify::recommended_watcher(move |event: notify::Result<notify::Event>| {
                        if let Ok(event) = &event {
                            let roots = git_roots.lock().unwrap();
                            if !event.paths.is_empty()
                                && event
                                    .paths
                                    .iter()
                                    .all(|p| roots.iter().any(|r| p.starts_with(r)))
                            {
                                return;
                            }
                        }
                        if !matches!(
                            event,
                            Ok(notify::Event {
                                kind: notify::EventKind::Access(_),
                                ..
                            })
                        ) {
                            flag.store(true, Ordering::Release)
                        }
                    })?;
                for root in d.roots()? {
                    w.watch(Path::new(&root), RecursiveMode::Recursive)?;
                }
                Ok(w)
            })();
            match watch {
                Ok(w) => watcher = Some(w),
                Err(e) => {
                    client.message(&app, format!("监听失败：{e}"));
                    watcher = None;
                }
            }
        }
        let dirty = client.dirty.swap(false, Ordering::Acquire);
        if !dirty && !refresh && Instant::now() < next {
            continue;
        }
        let scan = dirty || refresh || retry || watcher.is_none() || Instant::now() >= full;
        if scan {
            full = Instant::now() + Duration::from_secs(900)
        }
        client.busy.store(true, Ordering::Relaxed);
        let result = client.sync(&app, d, scan);
        client.busy.store(false, Ordering::Relaxed);
        next = Instant::now() + Duration::from_secs(30);
        match result {
            Ok(changed) => {
                if changed || scan {
                    client.message(&app, "同步完成".into());
                    let _ = app.emit("changed", ());
                }
                retry = false;
            }
            Err(e) => {
                retry = true;
                client.message(&app, format!("同步暂停，稍后重试 · {e:#}"));
                let _ = app.emit("changed", ());
            }
        }
    }
}
fn show(app: &AppHandle) {
    #[cfg(target_os = "macos")]
    let _ = app.show();
    if let Some(w) = app.get_webview_window("main") {
        let _ = w.show();
        let _ = w.unminimize();
        let _ = w.set_focus();
    }
}
pub fn run() {
    let builder = tauri::Builder::default()
        .plugin(tauri_plugin_single_instance::init(|app, _, _| show(app)));
    #[cfg(target_os = "macos")]
    let builder = builder.plugin(tauri_plugin_global_shortcut::Builder::new().build());
    let app = builder
        .setup(|app| {
            let client = Hub::new(app.path().app_local_data_dir()?)?;
            app.manage(client.clone());
            let open = MenuItem::with_id(app, "show", "打开云匣", true, None::<&str>)?;
            let exit = MenuItem::with_id(app, "exit", "退出云匣", true, None::<&str>)?;
            let quick = MenuItem::with_id(app, "quick", "随手记", true, None::<&str>)?;
            let menu = Menu::with_items(app, &[&open, &quick, &exit])?;
            crate::quick_note::register(app.handle().clone());
            TrayIconBuilder::new()
                .icon(app.default_window_icon().unwrap().clone())
                .tooltip("云匣")
                .menu(&menu)
                .show_menu_on_left_click(cfg!(target_os = "macos"))
                .on_menu_event(|app, event| match event.id().as_ref() {
                    "show" => show(app),
                    "quick" => {
                        let handle = app.clone();
                        std::thread::spawn(move || crate::quick_note::show(&handle));
                    }
                    "exit" => app.exit(0),
                    _ => {}
                })
                .on_tray_icon_event(|tray, event| {
                    if cfg!(windows) && matches!(
                        event,
                        TrayIconEvent::Click {
                            button: MouseButton::Left,
                            button_state: MouseButtonState::Up,
                            ..
                        }
                    ) {
                        show(tray.app_handle())
                    }
                })
                .build(app)?;
            let handle = app.handle().clone();
            let git_client = client.clone();
            let git_app = handle.clone();
            let startup = client.clone();
            let startup_app = handle.clone();
            std::thread::spawn(move || {
                for store in startup.clients() {
                    startup.restore_on_connect(&startup_app, store);
                }
            });
            std::thread::spawn(move || loop {
                if let Err(error) = git_client.repos.lock().unwrap().poll() {
                    if let Ok(active) = git_client.active() {
                        active.message(&git_app, format!("项目更新失败：{error:#}"));
                    }
                }
                let _ = git_app.emit("git-changed", ());
                std::thread::sleep(Duration::from_secs(300));
            });
            for store in client.clients() {
                Hub::start(&handle, store);
            }
            Ok(())
        })
        .on_window_event(|window, event| {
            if window.label() == "quick" {
                if let tauri::WindowEvent::CloseRequested { api, .. } = event {
                    api.prevent_close();
                    let _ = window.emit("quick-close", ());
                }
                return;
            }
            if let tauri::WindowEvent::DragDrop(drag) = event {
                use tauri::DragDropEvent;
                match drag {
                    DragDropEvent::Enter { .. } => {
                        let _ = window.emit("folder-drag", true);
                    }
                    DragDropEvent::Leave => {
                        let _ = window.emit("folder-drag", false);
                    }
                    DragDropEvent::Drop { paths, .. } => {
                        let _ = window.emit("folder-drag", false);
                        let store = window.state::<Arc<Hub>>().active();
                        let window = window.clone();
                        let paths = paths.clone();
                        tauri::async_runtime::spawn_blocking(move || {
                            let value = store
                                .and_then(|client| client.stage_drop(paths))
                                .unwrap_or_else(|e| json!({"error":format!("{e:#}")}));
                            let _ = window.emit("folder-drop", value);
                        });
                    }
                    _ => {}
                }
            }
            if let tauri::WindowEvent::CloseRequested { api, .. } = event {
                api.prevent_close();
                let _ = window.hide();
            }
        })
        .invoke_handler(tauri::generate_handler![rpc])
        .build(tauri::generate_context!())
        .expect("云匣启动失败");
    #[cfg(windows)]
    app.run(|_, _| {});
    #[cfg(target_os = "macos")]
    app.run(|app, event| {
        if let tauri::RunEvent::Reopen { .. } = event {
            show(app);
        }
    });
}

//! Git repositories have an independent lifecycle from mirrored directories.
mod accounts;
mod ssh;
mod vault;
mod browser;
mod search;
pub use search::SearchIndex;
pub use browser::browse;
mod drafts;
use super::*;
use accounts::{Account, Protect};
use rusqlite::{params, OptionalExtension};
use std::{
    io::Write,
    process::{Command, Stdio},
};

pub fn enclosing(dir: &Path) -> Result<Option<&Path>> {
    for path in dir.ancestors() {
        if path.join(".git").try_exists()? {
            return Ok(Some(path));
        }
    }
    Ok(None)
}
pub fn include_roots(primary: &Path, roots: &[PathBuf]) -> Result<()> {
    let db = Connection::open(primary)?;
    for dir in roots {
        if dir.join(".git").exists() {
            register(&db, dir)?;
        }
    }
    Ok(())
}
fn register(db: &Connection, dir: &Path) -> Result<()> {
    ensure!(dir.join(".git").exists(), "请选择包含 .git 的项目根目录");
    db.execute(
        "INSERT OR IGNORE INTO repos(local) VALUES(?)",
        [dir.to_str().context("无效路径")?],
    )?;
    Ok(())
}
pub(crate) fn discover(db: &Connection, cloud: &str, dir: &Path) -> Result<()> {
    register(db, dir)?;
    db.execute(
        "INSERT OR IGNORE INTO git_roots VALUES(?,?)",
        params![cloud, dir.to_str()],
    )?;
    Ok(())
}

fn project_trust(db: &Connection, path: &str) -> Result<bool> {
    let trusted = db
        .query_row("SELECT trusted FROM repos WHERE local=?", [path], |r| {
            r.get(0)
        })
        .context("未登记此项目")?;
    ensure!(Path::new(path).join(".git").exists(), "项目目录不可用");
    Ok(trusted)
}

fn git() -> Command {
    let mut cmd = Command::new("git");
    #[cfg(windows)]
    {
        use std::os::windows::process::CommandExt;
        cmd.creation_flags(0x08000000);
    }
    cmd.env("GIT_TERMINAL_PROMPT", "0")
        .env("GCM_INTERACTIVE", "never")
        .env("GIT_SSH_COMMAND", "ssh -o BatchMode=yes")
        .env("GIT_LITERAL_PATHSPECS", "1");
    cmd
}
fn output(cmd: &mut Command, input: Option<&[u8]>) -> Result<Vec<u8>> {
    let mut child = cmd
        .stdin(if input.is_some() {
            Stdio::piped()
        } else {
            Stdio::null()
        })
        .stdout(Stdio::piped())
        .stderr(Stdio::piped())
        .spawn()
        .context("请安装 Git 并重启云匣")?;
    if let Some(data) = input {
        let mut pipe = child.stdin.take().unwrap();
        // Drain both output streams while Git reads a binary patch.
        return std::thread::scope(|scope| {
            let writer = scope.spawn(move || pipe.write_all(data));
            let out = finish(child)?;
            writer.join().unwrap()?;
            Ok(out)
        });
    }
    finish(child)
}
fn finish(child: std::process::Child) -> Result<Vec<u8>> {
    let out = child.wait_with_output()?;
    if !out.status.success() {
        let msg = String::from_utf8_lossy(&out.stderr);
        let text = if msg.contains("://") && msg.contains('@') {
            "Git 操作失败，请检查远程地址和登录状态"
        } else {
            msg.trim()
        };
        bail!("Git：{}", text.chars().take(600).collect::<String>())
    }
    Ok(out.stdout)
}
struct Repo<'a> {
    path: &'a str,
    remote: String,
    account: Option<&'a Account>,
    url: String,
    targets: Vec<Value>,
}
impl<'a> Repo<'a> {
    fn local(path: &'a str) -> Self {
        Self {
            path,
            remote: "origin".into(),
            account: None,
            url: String::new(),
            targets: vec![],
        }
    }
    fn profile(&self) -> Result<&Account> {
        self.account.context("请在「远程与账户」中指定匹配的账户")
    }
    fn network(&self, args: &[&str]) -> Result<()> {
        let mut cmd = self.cmd();
        let _key = self.profile()?.network(&mut cmd, &self.url)?;
        output(cmd.args(args), None)?;
        Ok(())
    }
    fn cmd(&self) -> Command {
        let mut c = git();
        c.args([
            "-C",
            self.path,
            "-c",
            "core.quotepath=false",
            "-c",
            "color.ui=false",
            "--no-pager",
        ]);
        if let Some(a) = self.account {
            if !a.author.is_empty() {
                c.env("GIT_AUTHOR_NAME", &a.author)
                    .env("GIT_COMMITTER_NAME", &a.author);
            }
            if !a.email.is_empty() {
                c.env("GIT_AUTHOR_EMAIL", &a.email)
                    .env("GIT_COMMITTER_EMAIL", &a.email);
            }
        }
        c
    }
    fn run(&self, args: &[&str]) -> Result<String> {
        Ok(String::from_utf8(output(self.cmd().args(args), None)?)?
            .trim_end_matches(['\r', '\n'])
            .to_string())
    }
    fn branch(&self) -> Result<String> {
        self.run(&["symbolic-ref", "--quiet", "--short", "HEAD"])
            .context("当前处于分离 HEAD，请先切换到工作分支")
    }
    fn project(&self) -> Result<String> {
        self.profile()?.project(&self.url)
    }
    fn ensure_idle(&self) -> Result<()> {
        let dir = PathBuf::from(self.run(&["rev-parse", "--absolute-git-dir"])?);
        for marker in [
            "MERGE_HEAD",
            "rebase-apply",
            "rebase-merge",
            "CHERRY_PICK_HEAD",
            "REVERT_HEAD",
            "BISECT_LOG",
        ] {
            ensure!(!dir.join(marker).exists(), "请先完成当前 Git 操作")
        }
        Ok(())
    }
    fn status(&self) -> Result<Status> {
        let branch = self.branch()?;
        let raw = self.run(&["status", "--porcelain=v1", "-z", "--no-renames", "-uall"])?;
        let changes = raw
            .split_terminator('\0')
            .map(|line| (line[3..].to_owned(), line[..2].to_owned()))
            .collect::<Vec<_>>();
        let remote = format!("refs/remotes/{}/{branch}", self.remote);
        let has_remote = self
            .run(&["for-each-ref", "--format=%(refname)", &remote])?
            .lines()
            .any(|s| s == remote);
        let mut ahead = 0;
        let mut behind = 0;
        if has_remote {
            let counts = self.run(&[
                "rev-list",
                "--left-right",
                "--count",
                &format!("HEAD...{remote}"),
            ])?;
            let (a, b) = counts.split_once('\t').context("未找到提交计数")?;
            ahead = a.parse()?;
            behind = b.parse()?;
        } else if let Ok(count) = self.run(&["rev-list", "--count", "HEAD"]) {
            ahead = count.parse()?;
        }
        Ok(Status {
            branch,
            changes,
            ahead,
            behind,
            has_remote,
        })
    }
    fn fetch(&self) -> Result<()> {
        self.network(&[
            "fetch",
            "--prune",
            "--no-recurse-submodules",
            &self.remote,
            &format!("+refs/heads/*:refs/remotes/{}/*", self.remote),
        ])
    }
    fn push(&self, branch: &str, upstream: bool) -> Result<()> {
        self.check_push()?;
        let target = format!("HEAD:refs/heads/{branch}");
        if upstream {
            self.network(&["push", "-u", &self.remote, &target])
        } else {
            self.network(&["push", &self.remote, &target])
        }
    }
    fn check_push(&self) -> Result<()> {
        self.profile()?;
        ensure!(
            self.run(&["remote", "get-url", "--push", "--all", &self.remote])? == self.url,
            "该远程的推送地址和拉取地址不一致，请分别绑定远程"
        );
        Ok(())
    }
    fn sync(&self, mode: &str, device: &str) -> Result<String> {
        self.ensure_idle()?;
        self.fetch()?;
        let st = self.status()?;
        let b = &st.branch;
        if mode == "auto" && !st.changes.is_empty() {
            return self.auto_save(&st, device);
        }
        if st.behind > 0 {
            ensure!(
                st.ahead == 0,
                "分支已分叉，请先在开发工具中处理，不会自动合并"
            );
            ensure!(st.changes.is_empty(), "已获取更新，请先处理本机修改");
            self.run(&[
                "merge",
                "--ff-only",
                &format!("refs/remotes/{}/{b}", self.remote),
            ])?;
            return Ok("已快进拉取".into());
        }
        if mode == "pull" {
            ensure!(st.has_remote, "远程没有同名分支");
        }
        if matches!(mode, "sync" | "push") && st.ahead > 0 {
            ensure!(st.has_remote, "新分支首次发布请点击「推送」");
            self.push(b, false)?;
            return Ok("已推送提交".into());
        }
        Ok("已检查远程更新".into())
    }
}
struct Status {
    branch: String,
    changes: Vec<(String, String)>,
    ahead: u64,
    behind: u64,
    has_remote: bool,
}

pub struct Repositories {
    picked_key: Option<PathBuf>,
    accounts: Vec<Account>,
    protect: Protect,
    db: Connection,
    device: String,
}
impl Repositories {
    pub fn select_key(&mut self, key: Option<PathBuf>) {
        self.picked_key = key;
    }
    pub fn new(file: &Path, protect: Protect) -> Result<Self> {
        let db = Connection::open(file)?;
        let device = db.query_row("SELECT val FROM settings WHERE id='device'", [], |r| {
            r.get::<_, String>(0)
        })?;
        Ok(Self {
            accounts: Self::profiles(&db, protect)?,
            picked_key: None,
            protect,
            db,
            device: device[..8].into(),
        })
    }
    fn entries(&self) -> Result<Vec<Value>> {
        let mut q = self.db.prepare(
            "SELECT local,trusted,mode,color,tags,branch,error,coalesce(selected,''),coalesce(inherit,mode='draft') FROM repos LEFT JOIN git_preferences USING(local) ORDER BY local",
        )?;
        let rows=q.query_map([],|r|{
            let local:String=r.get(0)?;
            Ok(json!({"name":Path::new(&local).file_name().unwrap_or_default().to_string_lossy(),"path":local,
                "trusted":r.get::<_,bool>(1)?,"mode":r.get::<_,String>(2)?,"color":r.get::<_,String>(3)?,
                "tags":serde_json::from_str::<Vec<String>>(&r.get::<_,String>(4)?).unwrap_or_default(),
                "branch":r.get::<_,String>(5)?,"error":r.get::<_,String>(6)?,
                "remoteName":r.get::<_,String>(7)?,"inherited":r.get::<_,bool>(8)?,"accountId":"","draftBucket":"","targets":[],"remote":"","ahead":0,"behind":0,"changed":0}))
        })?;
        Ok(rows.collect::<rusqlite::Result<_>>()?)
    }
    fn list(&self, stores: &[String]) -> Result<Value> {
        let mut rows = self.entries()?;
        for row in &mut rows {
            if row["trusted"] != true {
                continue;
            }
            let path = s(row, "path").to_owned();
            if !Path::new(&path).join(".git").exists() {
                row["error"] = json!("项目目录不可用");
                continue;
            }
            let repo = match self.route(&path, s(row, "remoteName")) {
                Ok(repo) => repo,
                Err(e) => {
                    row["error"] = json!(format!("{e:#}"));
                    continue;
                }
            };
            row["targets"] = json!(repo.targets);
            row["remoteName"] = json!(repo.remote);
            if let Some(a) = repo.account {
                row["accountId"] = json!(a.id);
                row["draftBucket"] = json!(a.draft_bucket);
                row["remote"] = json!(repo.project()?);
                if row["inherited"] == true {
                    row["mode"] = json!(a.mode);
                }
            } else if !repo.url.is_empty() {
                row["remote"] = json!("待绑定");
                row["error"] = json!("请选择远程对应的代码账户");
            }
            match repo.status() {
                Ok(st) => {
                    if row["branch"] != st.branch {
                        self.db.execute(
                            "UPDATE repos SET branch=? WHERE local=?",
                            params![st.branch, path],
                        )?;
                    }
                    row["branch"] = json!(st.branch);
                    row["ahead"] = json!(st.ahead);
                    row["behind"] = json!(st.behind);
                    row["changed"] = json!(st.changes.len());
                }
                Err(e) => row["error"] = json!(format!("{e:#}")),
            }
        }
        Ok(json!({"accounts":self.accounts,"stores":stores,"repos":rows}))
    }
    pub fn poll(&self) -> Result<()> {
        for row in self.entries()? {
            let path = s(&row, "path");
            if row["trusted"] != true || !Path::new(path).join(".git").exists() {
                continue;
            }
            let result = (|| -> Result<_> {
                let repo = self.route(path, s(&row, "remoteName"))?;
                let Some(a) = repo.account else {
                    return Ok(None);
                };
                let mode = if row["inherited"] == true {
                    a.mode.as_str()
                } else {
                    s(&row, "mode")
                };
                if mode == "manual" {
                    return Ok(None);
                }
                repo.sync(mode, &self.device)?;
                Ok(Some(repo.branch()?))
            })();
            if matches!(result, Ok(None)) {
                continue;
            }
            let branch = result
                .as_ref()
                .ok()
                .and_then(Option::as_deref)
                .unwrap_or(s(&row, "branch"));
            self.db.execute(
                "UPDATE repos SET error=?,branch=? WHERE local=?",
                params![
                    result
                        .as_ref()
                        .err()
                        .map(|e| format!("{e:#}"))
                        .unwrap_or_default(),
                    branch,
                    path
                ],
            )?;
        }
        Ok(())
    }
    pub fn command(
        &mut self,
        p: &Value,
        dir: Option<&Path>,
        stores: &[String],
        draft: impl Fn(&str) -> Result<Oss>,
    ) -> Result<Value> {
        let op = s(p, "op");
        let path = s(p, "path");
        match op {
            "list" => return self.list(stores),
            "accounts" => return Ok(json!({"accounts":self.accounts,"stores":stores})),
            "saveAccount" | "removeAccount" | "remotes" => return self.manage(p, stores, draft),
            "clone" => return self.attach(p, dir),
            "add" => {
                let Some(dir) = dir else {
                    return Ok(json!("已取消"));
                };
                register(&self.db, dir)?;
                return Ok(json!("已登记，请确认信任后管理"));
            }
            _ => {}
        }
        let trusted = project_trust(&self.db, path)?;
        if op == "open" {
            return Ok(json!(path));
        }
        if op == "trust" {
            let repo = Repo::local(path);
            ensure!(
                repo.run(&["rev-parse", "--show-prefix"])?.is_empty(),
                "请选择项目根目录"
            );
            self.db
                .execute("UPDATE repos SET trusted=1 WHERE local=?", [path])?;
            return Ok(json!("已添加项目，请核对账户和同步策略"));
        }
        ensure!(trusted, "请先确认信任此项目");
        if matches!(op, "bind" | "link" | "create") {
            return self.attach(p, None);
        }
        if op == "pushMany" {
            return self.multi_push(path, p);
        }
        let selected: String = self
            .db
            .query_row(
                "SELECT selected FROM git_preferences WHERE local=?",
                [path],
                |r| r.get(0),
            )
            .optional()?
            .unwrap_or_default();
        let repo = self.route(path, &selected)?;
        let bucket = repo.account.map_or("", |a| a.draft_bucket.as_str());
        let cloud = if matches!(op, "save" | "drafts" | "restore" | "diff")
            && !bucket.is_empty()
            && !s(p, "id").starts_with("git:")
        {
            Some(draft(bucket)?)
        } else {
            None
        };
        let store = cloud.as_ref();
        if op == "commit" && !repo.url.is_empty() {
            repo.profile()?;
        }
        if op == "save" {
            ensure!(store.is_some(), "此账户未授权 OSS 草稿，请先选择存储桶");
        }
        let branch = s(p, "branch");
        let msg = match op {
            "settings" => {
                let tx = self.db.unchecked_transaction()?;
                let mode = s(p, "mode");
                accounts::valid_mode(mode)?;
                tx.execute("INSERT INTO git_preferences VALUES(?,?,?) ON CONFLICT(local) DO UPDATE SET inherit=excluded.inherit",params![path,selected,p["inherited"]==true])?;
                let tags: Vec<String> = serde_json::from_value(p["tags"].clone())?;
                tx.execute(
                    "UPDATE repos SET mode=?,color=?,tags=?,error='' WHERE local=?",
                    params![mode, s(p, "color"), serde_json::to_string(&tags)?, path],
                )?;
                tx.commit()?;
                "已保存项目设置".into()
            }
            "web" => {
                return Ok(json!(format!(
                    "{}/{}",
                    repo.profile()?.server,
                    repo.project()?
                )))
            }
            "code" => return Ok(json!(path)),
            "history" => {
                return Ok(json!(repo
                    .run(&["log", "-100", "--format=%h  %cs  %an  %s"])?
                    .lines()
                    .collect::<Vec<_>>()))
            }
            "branches" => {
                return Ok(json!(repo
                    .run(&[
                        "for-each-ref",
                        "--format=%(refname:short)",
                        "refs/heads",
                        &format!("refs/remotes/{}", repo.remote)
                    ])?
                    .lines()
                    .filter(|b| *b != format!("{}/HEAD", repo.remote) && *b != repo.remote)
                    .collect::<Vec<_>>()))
            }
            "switch" => {
                repo.ensure_idle()?;
                ensure!(
                    repo.run(&["status", "--porcelain"])?.is_empty(),
                    "请先提交或处理本地修改后再切换"
                );
                let target = branch
                    .strip_prefix(&format!("{}/", repo.remote))
                    .unwrap_or(branch);
                ensure!(
                    !target.starts_with('-') && !target.starts_with("yunxia/"),
                    "请选择普通工作分支，自动草稿请从草稿列表恢复"
                );
                repo.run(&["check-ref-format", &format!("refs/heads/{target}")])?;
                if p["create"] == true {
                    ensure!(target == branch, "请输入本地分支名称");
                    repo.run(&["switch", "-c", target])?;
                } else if target != branch
                    && repo
                        .run(&["show-ref", "--verify", &format!("refs/heads/{target}")])
                        .is_err()
                {
                    repo.run(&["switch", "--track", branch])?;
                } else {
                    repo.run(&["switch", target])?;
                }
                format!("已切换至 {target}")
            }
            "fetch" => {
                repo.fetch()?;
                "已获取更新".into()
            }
            "sync" | "pull" => repo.sync(op, &self.device)?,
            "push" => {
                repo.ensure_idle()?;
                repo.push(&repo.branch()?, true)?;
                "已推送提交".into()
            }
            "changes" => return repo.changes(),
            "commit" | "save" => repo.selected(p, store, &self.device)?,
            "drafts" => return repo.drafts(store),
            "diff" | "restore" => repo.view_draft(store, s(p, "id"), op == "restore")?,
            _ => bail!("未知项目操作"),
        };
        if matches!(op, "fetch" | "sync" | "pull" | "push" | "switch") {
            self.db
                .execute("UPDATE repos SET error='' WHERE local=?", [path])?;
        }
        Ok(json!(msg))
    }
}

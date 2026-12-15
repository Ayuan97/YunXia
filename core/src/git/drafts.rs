use super::*;
use std::collections::{HashMap, HashSet};

const DRAFT_ROOT: &str = ".yunxia/drafts/";

pub struct DraftSources {
    device: String,
    paths: HashSet<String>,
    buckets: HashMap<String, HashMap<String, Vec<String>>>,
}

impl Repositories {
    pub fn draft_sources(&self) -> Result<DraftSources> {
        let mut sources = DraftSources {
            device: self.device.clone(),
            paths: HashSet::new(),
            buckets: HashMap::new(),
        };
        for row in self.entries()? {
            let path = s(&row, "path");
            if row["trusted"] != true || !Path::new(path).join(".git").exists() {
                continue;
            }
            let Ok(repo) = self.route(path, s(&row, "remoteName")) else {
                continue;
            };
            let Some(account) = repo.account else {
                continue;
            };
            if let Ok(Value::Array(items)) = repo.drafts(None) {
                if items.iter().any(|item| s(item, "device") != self.device) {
                    sources.paths.insert(path.to_owned());
                    continue;
                }
            }
            if !account.draft_bucket.is_empty() {
                let hash = repo.draft_hash()?;
                sources
                    .buckets
                    .entry(account.draft_bucket.clone())
                    .or_default()
                    .entry(hash)
                    .or_default()
                    .push(path.to_owned());
            }
        }
        Ok(sources)
    }
}

impl DraftSources {
    // Scan the draft index once per authorized bucket, outside the repository lock.
    pub fn other_drafts(mut self, store: impl Fn(&str) -> Result<Oss>) -> Result<Value> {
        for (bucket, projects) in self.buckets {
            let Ok(cloud) = store(&bucket) else { continue };
            // A disconnected account must not hide other accounts' draft hints.
            let _ = cloud.list(DRAFT_ROOT, |obj| {
                let parts = obj.key[DRAFT_ROOT.len()..].split('/').collect::<Vec<_>>();
                if let [hash, _, device, _, _] = parts.as_slice() {
                    if *device != self.device {
                        if let Some(paths) = projects.get(*hash) {
                            self.paths.extend(paths.iter().cloned());
                        }
                    }
                }
                Ok(())
            });
        }
        Ok(json!(self.paths))
    }
}

fn eligible(path: &str) -> bool {
    !path.to_lowercase().split('/').any(|n| {
        matches!(
            n,
            ".git"
                | "node_modules"
                | "target"
                | "dist"
                | "build"
                | "__pycache__"
                | ".venv"
                | ".ssh"
                | ".aws"
                | ".npmrc"
                | ".netrc"
                | "id_rsa"
                | "id_ed25519"
                | "credentials"
                | "credentials.json"
                | "secrets.json"
        ) || n.starts_with(".env")
            || n.contains("accesskey")
            || [".pem", ".key", ".p12", ".pfx", ".jks", ".keystore", ".kdbx"]
                .iter()
                .any(|ext| n.ends_with(ext))
    })
}
fn paths(files: &[String]) -> Vec<u8> {
    files.iter().flat_map(|p| p.bytes().chain([0])).collect()
}
impl Repo<'_> {
    fn available(&self, st: &Status) -> Result<HashSet<String>> {
        let ignored = self.run(&[
            "ls-files",
            "--cached",
            "--ignored",
            "--exclude-standard",
            "-z",
        ])?;
        let skip = ignored.split_terminator('\0').collect::<HashSet<_>>();
        Ok(st
            .changes
            .iter()
            .filter(|(file, status)| {
                let f = Path::new(self.path).join(file);
                eligible(file)
                    && !skip.contains(file.as_str())
                    && !status.contains('U')
                    && !f.is_symlink()
                    && !f.is_dir()
            })
            .map(|(file, _)| file.clone())
            .collect())
    }
    pub(super) fn changes(&self) -> Result<Value> {
        let st = self.status()?;
        let allowed = self.available(&st)?;
        Ok(Value::Array(st.changes.iter().map(|(file,status)|json!({"file":file,"status":status,"allowed":allowed.contains(file)})).collect()))
    }
    // A private index snapshots the chosen paths without altering the developer's index.
    fn snapshot(&self, base: &str, files: &[String]) -> Result<String> {
        let tmp = tempfile::tempdir()?;
        let cmd = || {
            let mut c = self.cmd();
            c.env("GIT_INDEX_FILE", tmp.path().join("index"));
            c
        };
        output(cmd().args(["read-tree", base]), None)?;
        output(
            cmd().args(["add", "-A", "--pathspec-from-file=-", "--pathspec-file-nul"]),
            Some(&paths(files)),
        )?;
        Ok(String::from_utf8(output(cmd().arg("write-tree"), None)?)?
            .trim()
            .into())
    }
    fn patch(&self, base: &str, tree: &str) -> Result<Vec<u8>> {
        output(
            self.cmd().args([
                "diff",
                "--binary",
                "--no-ext-diff",
                "--no-textconv",
                "--no-renames",
                "--src-prefix=a/",
                "--dst-prefix=b/",
                base,
                tree,
                "--",
            ]),
            None,
        )
    }
    fn draft_hash(&self) -> Result<String> {
        let profile = self.profile()?;
        let slug = if profile.provider == "github" {
            self.project()?.to_lowercase()
        } else {
            format!("{}/{}", profile.server, self.project()?)
        };
        Ok(blake3::hash(slug.as_bytes()).to_hex().to_string())
    }
    fn prefix(&self) -> Result<String> {
        Ok(format!("{DRAFT_ROOT}{}/", self.draft_hash()?))
    }
    pub(super) fn selected(&self, p: &Value, store: Option<&Oss>, device: &str) -> Result<String> {
        self.ensure_idle()?;
        let files: Vec<String> = serde_json::from_value(p["files"].clone())?;
        let st = self.status()?;
        let allowed = self.available(&st)?;
        ensure!(
            !files.is_empty() && files.iter().all(|file| allowed.contains(file)),
            "文件已变化或受保护，请重新选择"
        );
        if p["op"] == "commit" {
            let message = s(p, "message").trim();
            ensure!(!message.is_empty(), "请输入提交说明");
            let new = st
                .changes
                .iter()
                .filter(|(file, status)| status == "??" && files.contains(file))
                .map(|(file, _)| file.clone())
                .collect::<Vec<_>>();
            if !new.is_empty() {
                output(
                    self.cmd()
                        .args(["add", "-N", "--pathspec-from-file=-", "--pathspec-file-nul"]),
                    Some(&paths(&new)),
                )?;
            }
            output(
                self.cmd().args([
                    "commit",
                    "--only",
                    "-m",
                    message,
                    "--pathspec-from-file=-",
                    "--pathspec-file-nul",
                ]),
                Some(&paths(&files)),
            )?;
            return Ok("已提交所选文件，未直接推送".into());
        }
        let store = store.context("请连接私有 OSS")?;
        let prefix = self.prefix()?;
        let base = self
            .run(&["rev-parse", "--verify", "HEAD"])
            .context("请先创建初始提交")?;
        ensure!(
            st.has_remote && st.ahead == 0,
            "请先获取更新并将当前基础提交推送到远端，确保另一台设备可用"
        );
        let tree = self.snapshot(&base, &files)?;
        let patch = self.patch(&base, &tree)?;
        ensure!(!patch.is_empty(), "没有可保存的改动");
        let key = format!(
            "{prefix}{}/{device}/{base}/{}.zst",
            hex::encode(&st.branch),
            uuid()
        );
        store.put(&key, zstd::encode_all(patch.as_slice(), 3)?)?;
        Ok(format!("已保存 {} 个文件的 OSS 草稿", files.len()))
    }
    pub(super) fn auto_save(&self, st: &Status, device: &str) -> Result<String> {
        ensure!(
            st.has_remote && st.ahead == 0,
            "自动草稿已暂停，请先推送本地基础提交"
        );
        ensure!(!st.branch.starts_with("yunxia/"), "请切回普通工作分支");
        let files = self.available(st)?.into_iter().collect::<Vec<_>>();
        if files.is_empty() {
            return Ok("没有可自动保存的更改".into());
        }
        let base = self.run(&["rev-parse", "HEAD"])?;
        let tree = self.snapshot(&base, &files)?;
        let branch = format!("yunxia/{device}/{}", st.branch);
        let remote = format!("refs/remotes/{}/{branch}", self.remote);
        let previous = self.run(&["rev-parse", "--verify", &remote]).ok();
        let mut args = vec!["commit-tree", &tree, "-p", &base, "-m", "云匣 · 工作草稿"];
        if let Some(prev) = previous.as_deref() {
            if self
                .run(&["show", "-s", "--format=%T %P", prev])?
                .starts_with(&format!("{tree} {base}"))
            {
                return Ok("草稿已是最新".into());
            }
            if prev != base {
                args.extend(["-p", prev]);
            }
        }
        self.check_push()?;
        let commit = self.run(&args)?;
        self.network(&[
            "push",
            &self.remote,
            &format!("{commit}:refs/heads/{branch}"),
        ])?;
        Ok("已更新独立草稿分支".into())
    }
    pub(super) fn drafts(&self, store: Option<&Oss>) -> Result<Value> {
        let mut items = vec![];
        for line in self
            .run(&[
                "for-each-ref",
                "--format=%(refname)%09%(objectname)%09%(committerdate:iso8601-strict)",
                &format!("refs/remotes/{}/yunxia/", self.remote),
            ])?
            .lines()
        {
            let cols = line.split('\t').collect::<Vec<_>>();
            let Some((device, branch)) = cols[0]
                .trim_start_matches(&format!("refs/remotes/{}/yunxia/", self.remote))
                .split_once('/')
            else {
                continue;
            };
            items.push(json!({"id":format!("git:{device}/{branch}:{}",cols[1]),"source":"auto","time":cols[2],"device":device,"branch":branch}))
        }
        if let Some(cloud) = store {
            let prefix = self.prefix()?;
            cloud.list(&prefix,|obj|{
                let parts=obj.key[prefix.len()..].split('/').collect::<Vec<_>>();
                if let [b,device,_,_]=parts.as_slice(){
                    let branch=String::from_utf8(hex::decode(b)?)?;
                    items.push(json!({"id":obj.key,"source":"OSS","time":obj.last_modified,"device":device,"branch":branch}))
                }
                Ok(())
            })?;
        }
        items.sort_by(|a, b| s(b, "time").cmp(s(a, "time")));
        Ok(Value::Array(items))
    }
    pub(super) fn view_draft(
        &self,
        store: Option<&Oss>,
        id: &str,
        restore: bool,
    ) -> Result<String> {
        let (branch, base, patch) = if let Some(data) = id.strip_prefix("git:") {
            let (name, sha) = data.rsplit_once(':').context("草稿无效")?;
            let branch = name.split_once('/').context("草稿分支无效")?.1;
            let refname = format!("refs/remotes/{}/yunxia/{name}", self.remote);
            self.run(&["check-ref-format", &refname])?;
            ensure!(
                self.run(&["rev-parse", "--verify", &refname])? == sha,
                "草稿已更新，请重新预览"
            );
            let base = self.run(&["rev-parse", &format!("{sha}^1")])?;
            (branch.to_owned(), base.clone(), self.patch(&base, sha)?)
        } else {
            let prefix = self.prefix()?;
            let parts = id
                .strip_prefix(&prefix)
                .context("草稿不属于本仓库")?
                .split('/')
                .collect::<Vec<_>>();
            ensure!(parts.len() == 4 && !parts.contains(&".."), "非法草稿路径");
            let data = store.context("请连接 OSS")?.get(id, "")?;
            (
                String::from_utf8(hex::decode(parts[0])?)?,
                parts[2].to_owned(),
                zstd::decode_all(data)?,
            )
        };
        if !restore {
            let text = String::from_utf8_lossy(&patch);
            return Ok(format!("分支 {branch} · 基础提交 {base}\n\n{text}"));
        }
        self.ensure_idle()?;
        ensure!(self.branch()? == branch, "请先切换到 {branch}");
        ensure!(
            self.run(&["rev-parse", "HEAD"])? == base,
            "基础提交不一致，请先核对版本，未覆盖本地文件"
        );
        ensure!(
            self.run(&["status", "--porcelain"])?.is_empty(),
            "工作区存在修改，未恢复草稿"
        );
        output(
            self.cmd().args(["apply", "--check", "--binary", "-"]),
            Some(&patch),
        )?;
        output(self.cmd().args(["apply", "--binary", "-"]), Some(&patch))?;
        Ok("已恢复至工作区，尚未提交".into())
    }
}

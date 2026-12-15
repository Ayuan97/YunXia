use super::*;
use reqwest::blocking::Client;

use base64::{engine::general_purpose::STANDARD, Engine};
use reqwest::Url;
use serde::{Deserialize, Serialize};

#[derive(Clone, Default, Serialize, Deserialize)]
#[serde(default, rename_all = "camelCase")]
pub(super) struct Account {
    pub id: String,
    pub label: String,
    pub provider: String,
    pub server: String,
    pub login: String,
    pub author: String,
    pub email: String,
    pub ssh_key: String,
    #[serde(skip_deserializing, serialize_with = "ssh::present")]
    pub managed_ssh: Option<ssh::ManagedKey>,
    pub mode: String,
    pub draft_bucket: String,
    pub vault_bucket: String,
    pub auth: String,
    #[serde(skip)]
    pub token: String,
}
pub(super) fn valid_mode(mode: &str) -> Result<()> {
    ensure!(
        matches!(mode, "manual" | "draft" | "auto" | "smart" | "push"),
        "请选择策略"
    );
    Ok(())
}
fn part(s: &str) -> Result<&str> {
    ensure!(
        !s.is_empty()
            && !s.starts_with('-')
            && s != ".."
            && s != "."
            && s.chars().all(|c| c.is_alphanumeric() || "._-".contains(c)),
        "无效的项目或分组名称"
    );
    Ok(s)
}
fn slug(s: &str) -> Result<String> {
    let s = s.trim_end_matches('/');
    let s = s.strip_suffix(".git").unwrap_or(s);
    for segment in s.split('/') {
        part(segment)?;
    }
    Ok(s.to_string())
}
fn github_token(login: &str) -> Result<String> {
    let mut cmd = git();
    cmd.args(["credential-manager", "get"]);
    let mut request = "protocol=https\nhost=github.com\n".to_string();
    if login.is_empty() {
        cmd.env_remove("GIT_TERMINAL_PROMPT")
            .env("GCM_INTERACTIVE", "always");
        output(
            git()
                .env_remove("GIT_TERMINAL_PROMPT")
                .env_remove("GCM_INTERACTIVE")
                .args(["credential-manager", "github", "login", "--browser"]),
            None,
        )
        .context("GitHub 授权未完成，请确认 Git Credential Manager 已安装")?;
    } else {
        request.push_str(&format!("username={}\n", part(login)?));
    }
    request.push('\n');
    let result = output(&mut cmd, Some(request.as_bytes()))
        .map_err(|_| anyhow::anyhow!("GitHub 连接失败，请使用 Git Credential Manager 登录"))?;
    let token = std::str::from_utf8(&result)?
        .lines()
        .find_map(|l| l.strip_prefix("password="))
        .context("请重新连接 GitHub")?
        .to_owned();
    Ok(token)
}

impl Account {
    pub(super) fn validate(&mut self) -> Result<()> {
        valid_mode(&self.mode)?;
        self.server = match self.provider.as_str() {
            "github" => "https://github.com".into(),
            "gitee" => "https://gitee.com".into(),
            "gitlab" | "custom" => {
                let u = Url::parse(self.server.trim()).context("请输入完整的 HTTPS 地址")?;
                ensure!(
                    u.scheme() == "https"
                        && u.host().is_some()
                        && u.username().is_empty()
                        && u.password().is_none()
                        && u.query().is_none()
                        && u.fragment().is_none(),
                    "服务器需使用不含凭据的 HTTPS 地址"
                );
                u.as_str().trim_end_matches('/').to_string()
            }
            _ => bail!("不支持的平台"),
        };
        ensure!(
            !self.author.contains(['\n', '\r']) && !self.email.contains(['\n', '\r']),
            "提交身份不能换行"
        );
        if !self.ssh_key.is_empty() {
            ensure!(Path::new(&self.ssh_key).is_file(), "SSH 私钥路径不可用")
        }
        match self.auth.as_str() {
            "gcm" => ensure!(self.provider == "github", "浏览器登录仅用于 GitHub"),
            "token" => ensure!(!self.token.is_empty(), "请填写访问令牌"),
            "ssh" => ensure!(!self.ssh_key.is_empty() || self.managed_ssh.is_some(), "请选择 SSH 私钥"),
            _ => bail!("请选择认证方式"),
        }
        if self.provider == "custom" || self.auth == "ssh" {
            part(&self.login)?;
        }
        Ok(())
    }
    fn api(&self) -> Result<Api<'_>> {
        let base = match self.provider.as_str() {
            "github" => "https://api.github.com".to_string(),
            "gitlab" => format!("{}/api/v4", self.server),
            "gitee" => "https://gitee.com/api/v5".to_string(),
            _ => bail!("自定义 Git 服务器请手动填写仓库地址"),
        };
        ensure!(self.auth != "ssh", "仅 SSH 账户请填写仓库地址");
        let token = if self.auth == "gcm" {
            github_token(&self.login)?
        } else {
            self.token.clone()
        };
        let client = Client::builder()
            .user_agent("YunXia-Desktop")
            .redirect(reqwest::redirect::Policy::none())
            .timeout(std::time::Duration::from_secs(35))
            .build()?;
        let api = Api {
            base,
            client,
            token,
            provider: &self.provider,
        };
        if self.auth == "gcm" && !self.login.is_empty() {
            ensure!(
                api.login()?.eq_ignore_ascii_case(&self.login),
                "GitHub 身份与所选账户不一致，请检查系统凭据"
            );
        }
        Ok(api)
    }
    pub fn project(&self, url: &str) -> Result<String> {
        let base = Url::parse(&self.server)?;
        if let Some(path) = url.strip_prefix(&format!("{}/", self.server)) {
            return slug(path);
        }
        let ssh = if let Some(addr) = url.strip_prefix("git@") {
            let (host, path) = addr.split_once(':').context("SSH 地址格式不正确")?;
            ensure!(Some(host) == base.host_str(), "SSH 主机与账户不符");
            path.to_string()
        } else if url.starts_with("ssh://") {
            let u = Url::parse(url)?;
            ensure!(
                u.host() == base.host() && u.password().is_none(),
                "SSH 主机与账户不符"
            );
            u.path().trim_start_matches('/').to_string()
        } else {
            bail!("远程地址与所选账户不符")
        };
        slug(&ssh)
    }
    pub fn address(&self, raw: &str) -> Result<String> {
        let raw = raw.trim();
        let project = if raw.contains("://") || raw.starts_with("git@") {
            self.project(raw)?
        } else {
            slug(raw)?
        };
        if self.provider != "custom" {
            ensure!(project.contains('/'), "请填写分组/仓库名");
        }
        if raw.starts_with("ssh://") || raw.starts_with("git@") {
            return Ok(raw.into());
        }
        if self.auth == "ssh" || !self.ssh_key.is_empty() || self.managed_ssh.is_some() {
            return Ok(format!(
                "git@{}:{project}.git",
                Url::parse(&self.server)?.host_str().unwrap()
            ));
        }
        Ok(format!("{}/{project}.git", self.server))
    }
    pub fn network(&self, cmd: &mut Command, url: &str) -> Result<Option<tempfile::TempPath>> {
        self.project(url)?;
        if url.starts_with("https://") {
            ensure!(self.auth != "ssh", "请关联该项目的 SSH 地址");
            cmd.env("GIT_CONFIG_KEY_0", "credential.username")
                .env("GIT_CONFIG_VALUE_0", &self.login)
                .env("GIT_CONFIG_COUNT", "1");
            if self.auth == "token" {
                let token = STANDARD.encode(format!("{}:{}", self.login, self.token));
                cmd.env("GIT_CONFIG_COUNT", "3")
                    .env(
                        "GIT_CONFIG_KEY_1",
                        format!("http.{}/.extraHeader", self.server),
                    )
                    .env(
                        "GIT_CONFIG_VALUE_1",
                        format!("Authorization: Basic {token}"),
                    )
                    .env("GIT_CONFIG_KEY_2", "credential.helper")
                    .env("GIT_CONFIG_VALUE_2", "");
            }
            return Ok(None);
        }
        let temp = self.managed_ssh.as_ref().map(ssh::ManagedKey::for_git).transpose()?;
        let key = temp.as_deref().unwrap_or_else(|| Path::new(&self.ssh_key));
        if !key.as_os_str().is_empty() {
            let file = key
                .to_string_lossy()
                .replace(std::path::MAIN_SEPARATOR, "/")
                .replace('\'', "'\\''");
            cmd.env(
                "GIT_SSH_COMMAND",
                format!("ssh -o BatchMode=yes -o IdentitiesOnly=yes -i '{file}'"),
            );
        }
        Ok(temp)
    }
}
struct Api<'a> {
    base: String,
    client: Client,
    token: String,
    provider: &'a str,
}
impl Api<'_> {
    fn request(&self, path: &str, create: Option<Value>) -> Result<Value> {
        let url = format!("{}/{path}", self.base);
        let req = match create {
            Some(value) => self
                .client
                .post(url)
                .header("Content-Type", "application/json")
                .body(value.to_string()),
            None => self.client.get(url),
        };
        let resp = match self.provider {
            "gitlab" => req.header("PRIVATE-TOKEN", &self.token),
            "gitee" => req.header("Authorization", format!("token {}", self.token)),
            _ => req.bearer_auth(&self.token),
        }
        .send()?;
        ensure!(
            resp.status().is_success(),
            "平台返回 {}，请检查账户、API 权限和服务器地址",
            resp.status()
        );
        Ok(serde_json::from_reader(resp)?)
    }
    fn login(&self) -> Result<String> {
        let user = self.request("user", None)?;
        Ok(part(s(
            &user,
            if self.provider == "gitlab" {
                "username"
            } else {
                "login"
            },
        ))?
        .into())
    }
    fn list(&self) -> Result<Value> {
        let lab = self.provider == "gitlab";
        let path = if lab {
            "projects?membership=true&order_by=last_activity_at"
        } else {
            "user/repos?sort=updated"
        };
        let mut all = vec![];
        for page in 1.. {
            let result = self.request(&format!("{path}&per_page=100&page={page}"), None)?;
            let rows = result.as_array().context("仓库列表格式错误")?;
            for row in rows {
                let name = s(
                    row,
                    if lab {
                        "path_with_namespace"
                    } else {
                        "full_name"
                    },
                );
                let private = if lab {
                    row["visibility"] != "public"
                } else {
                    row["private"] == true
                };
                all.push(json!({"name":name,"private":private,"branch":s(row,"default_branch")}))
            }
            if rows.len() < 100 {
                break;
            }
        }
        Ok(json!(all))
    }
    pub fn create(&self, name: &str) -> Result<String> {
        let name = part(name.trim())?;
        let lab = self.provider == "gitlab";
        let result = if lab {
            self.request(
                "projects",
                Some(json!({"name":name,"path":name,"visibility":"private"})),
            )?
        } else {
            self.request("user/repos", Some(json!({"name":name,"private":true})))?
        };
        slug(s(
            &result,
            if lab {
                "path_with_namespace"
            } else {
                "full_name"
            },
        ))
    }
}

pub(super) type Protect = fn(&mut [u8], bool) -> Result<Vec<u8>>;
impl Repositories {
    pub(super) fn profiles(db: &Connection, protect: Protect) -> Result<Vec<Account>> {
        let mut profiles = vec![];
        let mut q = db.prepare("SELECT a.profile,a.secret,k.secret FROM git_accounts a
            LEFT JOIN git_ssh_keys k ON k.account=a.id ORDER BY a.rowid")?;
        let mut rows = q.query([])?;
        while let Some(row) = rows.next()? {
            let mut a: Account = serde_json::from_str(&row.get::<_, String>(0)?)?;
            if let Some(mut secret) = row.get::<_, Option<Vec<u8>>>(1)? {
                a.token = String::from_utf8(protect(&mut secret, false)?)?;
            }
            a.managed_ssh = row.get::<_, Option<Vec<u8>>>(2)?.map(|v| ssh::ManagedKey::load(v, protect));
            profiles.push(a);
        }
        if let Some(login) = db
            .query_row("SELECT val FROM settings WHERE id='github'", [], |r| {
                r.get::<_, String>(0)
            })
            .optional()?
        {
            profiles.insert(
                0,
                Account {
                    id: "github".into(),
                    label: format!("GitHub · {login}"),
                    login,
                    provider: "github".into(),
                    server: "https://github.com".into(),
                    auth: "gcm".into(),
                    mode: "draft".into(),
                    ..Default::default()
                },
            );
        }
        Ok(profiles)
    }
    fn by_id(&self, id: &str) -> Result<&Account> {
        self.accounts
            .iter()
            .find(|a| a.id == id)
            .context("请选择代码账户")
    }
    pub(super) fn manage(
        &mut self,
        p: &Value,
        stores: &[String],
        store: impl Fn(&str) -> Result<Oss>,
    ) -> Result<Value> {
        let op = s(p, "op");
        if op == "remotes" {
            return self.by_id(s(p, "accountId"))?.api()?.list();
        }
        let tx = self.db.unchecked_transaction()?;
        let msg = if op == "removeAccount" {
            let account = self.by_id(s(p, "accountId"))?;
            account.remove_vault_copy(&store)?;
            let id = &account.id;
            if id == "github" {
                tx.execute("DELETE FROM settings WHERE id='github'", [])?;
            }
            tx.execute("DELETE FROM git_ssh_keys WHERE account=?", [id])?;
            tx.execute("DELETE FROM git_accounts WHERE id=?", [id])?;
            tx.execute("UPDATE git_bindings SET account='' WHERE account=?", [id])?;
            "账户已移除，本机项目和系统凭据已保留"
        } else {
            let mut a: Account = serde_json::from_value(p.clone())?;
            let creating = a.id.is_empty();
            a.token = s(p, "token").trim().to_string();
            if creating {
                a.id = uuid();
                if a.auth == "gcm" {
                    a.login.clear()
                }
            } else {
                let old = self.by_id(&a.id)?;
                ensure!(
                    old.provider == a.provider && old.server == a.server
                        && (old.auth == a.auth || (old.auth == "gcm" && a.auth == "token")),
                    "更换平台或认证方式请添加新账户"
                );
                a.login = old.login.clone();
                if a.token.is_empty() {
                    a.token = old.token.clone();
                }
            }
            if a.auth != "token" {
                a.token.clear()
            }
            ensure!(
                a.draft_bucket.is_empty() || stores.contains(&a.draft_bucket),
                "请选择已连接的 OSS 桶"
            );
            let old = self.accounts.iter().find(|b| b.id == a.id);
            let destination = old.map(|b| b.vault_bucket.as_str())
                .filter(|name| !name.is_empty())
                .or_else(|| stores.first().map(String::as_str))
                .unwrap_or_default();
            ensure!(a.vault_bucket == destination, "当前存储桶已变化，请重新打开账户设置");
            let new_ssh = a.prepare_ssh(old, self.picked_key.as_deref(), self.protect)?;
            if a.auth == "ssh" && a.managed_ssh.is_none() {
                a.vault_bucket.clear();
            }
            a.validate()?;
            if a.provider != "custom" && a.auth != "ssh" && (creating || !s(p, "token").is_empty())
            {
                let login = a.api()?.login()?;
                ensure!(
                    creating || login.eq_ignore_ascii_case(&a.login),
                    "令牌所属账户不一致"
                );
                a.login = login;
            }
            ensure!(
                !self.accounts.iter().any(|b| a.id != b.id
                    && a.server == b.server
                    && a.login.eq_ignore_ascii_case(&b.login)),
                "该账户已添加"
            );
            if a.label.trim().is_empty() {
                a.label = format!("{} · {}", a.server.trim_start_matches("https://"), a.login);
            }
            let secret = if a.token.is_empty() {
                None
            } else {
                Some((self.protect)(&mut a.token.as_bytes().to_vec(), true)?)
            };
            a.sync_vault(old, new_ssh, &store)?;
            a.save_ssh(&tx)?;
            if a.id == "github" {
                tx.execute("DELETE FROM settings WHERE id='github'", [])?;
            }
            tx.execute(
                "INSERT OR REPLACE INTO git_accounts VALUES(?,?,?)",
                params![a.id, serde_json::to_string(&a)?, secret],
            )?;
            if a.vault_bucket.is_empty() {
                "代码账户已保存在本机"
            } else {
                "代码账户已保存并同步到 OSS"
            }
        };
        tx.commit()?;
        self.picked_key = None;
        self.accounts = Self::profiles(&self.db, self.protect)?;
        Ok(json!(msg))
    }
    fn assign(&self, path: &str, name: &str, url: &str, id: &str, select: bool) -> Result<()> {
        let tx = self.db.unchecked_transaction()?;
        tx.execute(
            "INSERT OR REPLACE INTO git_bindings VALUES(?,?,?,?)",
            params![path, name, url, id],
        )?;
        if select {
            tx.execute("INSERT INTO git_preferences VALUES(?,?,1) ON CONFLICT(local) DO UPDATE SET selected=excluded.selected,inherit=1",params![path,name])?;
            tx.execute("UPDATE repos SET error='' WHERE local=?", [path])?;
        }
        tx.commit()?;
        Ok(())
    }
    pub(super) fn attach(&self, p: &Value, folder: Option<&Path>) -> Result<Value> {
        let op = s(p, "op");
        let path = s(p, "path");
        let name = match s(p, "remoteName") {
            "" => "origin",
            v => part(v)?,
        };
        let raw = Repo::local(path);
        if op == "bind" {
            let url = raw.run(&["remote", "get-url", name])?;
            let id = s(p, "accountId");
            if !id.is_empty() {
                self.by_id(id)?.project(&url)?;
            }
            self.assign(path, name, &url, id, true)?;
            return Ok(json!(if id.is_empty() {
                "已解除账户绑定，暂停远程同步"
            } else {
                "已设置默认远程，跟随该账户的同步策略"
            }));
        }
        let a = self.by_id(s(p, "accountId"))?;
        let existing = if op == "clone" {
            String::new()
        } else {
            raw.run(&["remote"])?
        };
        ensure!(
            !existing.lines().any(|v| v == name),
            "该远程名已存在，请另选名称"
        );
        let project = if op == "create" {
            a.api()?.create(s(p, "name"))?
        } else {
            s(p, "remote").to_string()
        };
        let url = a.address(&project)?;
        if op == "clone" {
            let Some(dir) = folder else {
                return Ok(json!("已取消"));
            };
            ensure!(enclosing(dir)?.is_none(), "请在其他仓库之外选择目标目录");
            let dest = dir.join(a.project(&url)?.rsplit('/').next().unwrap());
            ensure!(!dest.exists(), "目标目录已存在");
            let mut cmd = git();
            let _key = a.network(&mut cmd, &url)?;
            output(cmd.args(["clone", "--", &url]).arg(&dest), None)?;
            register(&self.db, &dest)?;
            self.assign(dest.to_str().unwrap(), "origin", &url, &a.id, true)?;
            return Ok(json!("已克隆，请确认信任后管理"));
        }
        raw.run(&["remote", "add", name, &url])
            .with_context(|| format!("无法绑定 {project}，请检查本机项目"))?;
        self.assign(path, name, &url, &a.id, existing.is_empty())?;
        Ok(json!("已关联远程，未推送代码"))
    }
    fn matched(&self, path: &str, name: &str, url: &str) -> Result<Option<&Account>> {
        let binding = self
            .db
            .query_row(
                "SELECT url,account FROM git_bindings WHERE local=? AND remote=?",
                params![path, name],
                |r| Ok((r.get::<_, String>(0)?, r.get::<_, String>(1)?)),
            )
            .optional()?;
        if let Some((saved, id)) = binding {
            return Ok(self.accounts.iter().find(|a| a.id == id && saved == url));
        }
        let mut matches = self.accounts.iter().filter(|a| a.project(url).is_ok());
        let first = matches.next();
        Ok(if matches.next().is_some() {
            None
        } else {
            first
        })
    }
    pub(super) fn route<'a>(&'a self, path: &'a str, selected: &str) -> Result<Repo<'a>> {
        let mut repo = Repo::local(path);
        let names = repo.run(&["remote"])?;
        repo.remote = if !selected.is_empty() {
            selected.to_string()
        } else if names.lines().any(|n| n == "origin") {
            "origin".to_string()
        } else {
            names.lines().next().unwrap_or("origin").to_string()
        };
        for name in names.lines() {
            if part(name).is_err() {
                continue;
            }
            let url = repo.run(&["remote", "get-url", name])?;
            let profile = self.matched(path, name, &url)?;
            let safe = if url.contains("://") && url.contains('@') && !url.starts_with("ssh://git@")
            {
                "地址含凭据，已隐藏"
            } else {
                &url
            };
            repo.targets
                .push(json!({"name":name,"url":safe,"accountId":profile.map_or("",|a|&a.id)}));
            if name == repo.remote {
                repo.account = profile;
                repo.url = url;
            }
        }
        Ok(repo)
    }
    pub(super) fn multi_push(&self, path: &str, p: &Value) -> Result<Value> {
        let names: std::collections::BTreeSet<String> =
            serde_json::from_value(p["remotes"].clone())?;
        ensure!(!names.is_empty(), "请勾选推送目标");
        let mut targets = vec![];
        for name in names {
            let repo = self.route(path, &name)?;
            repo.check_push()?;
            targets.push(repo)
        }
        let mut sent = vec![];
        for repo in targets {
            repo.ensure_idle()?;
            repo.push(&repo.branch()?, false).with_context(|| {
                format!(
                    "推送到 {} 失败，之前已完成 {} 个目标",
                    repo.remote,
                    sent.len()
                )
            })?;
            sent.push(repo.remote);
        }
        Ok(json!(format!("已推送至 {}", sent.join("、"))))
    }
}

use super::*;
use serde::{Deserialize, Serialize};

const PREFIX: &str = ".yunxia/accounts/";

// Never serialize the local profile wholesale: paths and project policies are device-local.
#[derive(Serialize, Deserialize)]
struct Credential {
    provider: String,
    server: String,
    login: String,
    label: String,
    author: String,
    email: String,
    token: String,
    auth: String,
    has_ssh: bool,
}

impl Account {
    fn vault_key(&self) -> String {
        let identity = format!("{}\n{}", self.server, self.login.to_ascii_lowercase());
        format!(
            "{PREFIX}{}/{}/account.json",
            self.provider,
            blake3::hash(identity.as_bytes())
        )
    }

    pub(super) fn remove_vault_copy(&self, store: &impl Fn(&str) -> Result<Oss>) -> Result<()> {
        if !self.vault_bucket.is_empty() {
            let cloud = store(&self.vault_bucket)?.credential_store();
            let key = self.vault_key();
            cloud.delete(&key)?;
            if self.managed_ssh.is_some() {
                cloud.delete(&ssh_path(&key))?;
            }
        }
        Ok(())
    }

    pub(super) fn sync_vault(
        &self,
        old: Option<&Account>,
        new_ssh: bool,
        store: &impl Fn(&str) -> Result<Oss>,
    ) -> Result<()> {
        if self.vault_bucket.is_empty() {
            return Ok(());
        }
        if let Some(a) = old {
            if !new_ssh
                && a.vault_bucket == self.vault_bucket
                && a.auth == self.auth
                && a.token == self.token
                && a.label == self.label
                && a.author == self.author
                && a.email == self.email
                && a.managed_ssh.is_some() == self.managed_ssh.is_some()
            {
                return Ok(());
            }
        }
        let cloud = store(&self.vault_bucket)?.credential_store();
        cloud.require_private()?;
        let key = self.vault_key();
        if let Some(selected) = &self.managed_ssh {
            if new_ssh || old.is_some_and(|a| a.vault_bucket.is_empty()) {
                cloud.put(&ssh_path(&key), selected.open()?.into_bytes())?;
            }
        }
        let data = Credential {
            provider: self.provider.clone(),
            server: self.server.clone(),
            login: self.login.clone(),
            label: self.label.clone(),
            author: self.author.clone(),
            email: self.email.clone(),
            token: self.token.clone(),
            auth: self.auth.clone(),
            has_ssh: self.managed_ssh.is_some(),
        };
        cloud.put(&key, serde_json::to_vec(&data)?)?;
        Ok(())
    }
}

fn ssh_path(key: &str) -> String {
    format!("{}/id_ssh", parent(key))
}

impl Repositories {
    fn import_credential(&mut self, cloud: &Oss, key: &str) -> Result<bool> {
        let response = cloud.get(key, "")?;
        let data: Credential =
            serde_json::from_reader(response).map_err(|_| anyhow::anyhow!("凭据格式无效"))?;
        let sync_ssh = data.has_ssh;
        ensure!(
            !sync_ssh || matches!(data.provider.as_str(), "github" | "gitlab"),
            "此平台不支持 SSH 私钥恢复"
        );
        let mut a = Account {
            provider: data.provider,
            server: data.server,
            login: data.login,
            label: data.label,
            author: data.author,
            email: data.email,
            token: if data.auth == "token" {
                data.token
            } else {
                String::new()
            },
            vault_bucket: cloud.cfg.bucket.clone(),
            auth: data.auth,
            mode: "manual".into(),
            ..Default::default()
        };
        ensure!(
            !a.login.is_empty() && a.vault_key() == key,
            "凭据与代码账户不匹配"
        );
        let existing = self
            .accounts
            .iter()
            .position(|b| b.server == a.server && b.login.eq_ignore_ascii_case(&a.login));
        if let Some(index) = existing {
            let local = &self.accounts[index];
            if local.vault_bucket != a.vault_bucket || local.provider != a.provider {
                return Ok(false);
            }
            a.id = local.id.clone();
            a.mode = local.mode.clone();
            a.draft_bucket = local.draft_bucket.clone();
            if !sync_ssh {
                a.ssh_key = local.ssh_key.clone();
            }
        } else {
            a.id = uuid();
        }
        if sync_ssh {
            let text = cloud.get(&ssh_path(key), "")?.text()?;
            a.managed_ssh = Some(ssh::ManagedKey::seal(text, self.protect)?);
        }
        a.validate()?;
        let secret = if a.token.is_empty() {
            None
        } else {
            Some((self.protect)(&mut a.token.as_bytes().to_vec(), true)?)
        };
        let tx = self.db.unchecked_transaction()?;
        a.save_ssh(&tx)?;
        tx.execute(
            "INSERT OR REPLACE INTO git_accounts VALUES(?,?,?)",
            params![a.id, serde_json::to_string(&a)?, secret],
        )?;
        tx.commit()?;
        if let Some(index) = existing {
            self.accounts[index] = a;
        } else {
            self.accounts.push(a);
        }
        Ok(true)
    }

    pub fn restore_accounts(&mut self, store: Oss) -> Result<(usize, usize)> {
        let cloud = store.credential_store();
        let mut keys = std::collections::BTreeSet::new();
        cloud.list(PREFIX, |object| {
            if object.key.ends_with("/account.json") {
                keys.insert(object.key);
            }
            Ok(())
        })?;
        if !keys.is_empty() {
            cloud.require_private()?;
        }
        // A removed cloud account remains available locally until explicitly saved or removed.
        for a in &mut self.accounts {
            if a.vault_bucket == cloud.cfg.bucket && !keys.contains(&a.vault_key()) {
                let mut local = a.clone();
                local.vault_bucket.clear();
                self.db.execute(
                    "UPDATE git_accounts SET profile=? WHERE id=?",
                    params![serde_json::to_string(&local)?, a.id],
                )?;
                *a = local;
            }
        }
        let mut restored = 0;
        let mut skipped = 0;
        let mut failure = None;
        for key in keys {
            match self.import_credential(&cloud, &key) {
                Ok(true) => restored += 1,
                Ok(false) => skipped += 1,
                Err(e) => failure = Some(e),
            }
        }
        if let Some(e) = failure {
            bail!("已恢复 {restored} 个账户，部分凭据读取失败：{e:#}");
        }
        Ok((restored, skipped))
    }
}

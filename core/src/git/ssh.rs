use super::*;
use tempfile::NamedTempFile;

#[derive(Clone)]
pub(super) struct ManagedKey {
    sealed: Vec<u8>,
    protect: Protect,
}

// The UI and the JSON profile may see presence only, never key material.
pub(super) fn present<S: serde::Serializer>(
    key: &Option<ManagedKey>,
    s: S,
) -> Result<S::Ok, S::Error> {
    s.serialize_bool(key.is_some())
}

impl ManagedKey {
    pub(super) fn load(sealed: Vec<u8>, protect: Protect) -> Self {
        Self { sealed, protect }
    }

    pub(super) fn seal(mut text: String, protect: Protect) -> Result<Self> {
        let pem = text.trim();
        let kind = pem
            .lines()
            .next()
            .and_then(|s| s.strip_prefix("-----BEGIN "))
            .and_then(|s| s.strip_suffix("-----"))
            .unwrap_or("");
        ensure!(
            matches!(
                kind,
                "OPENSSH PRIVATE KEY"
                    | "RSA PRIVATE KEY"
                    | "EC PRIVATE KEY"
                    | "DSA PRIVATE KEY"
                    | "PRIVATE KEY"
                    | "ENCRYPTED PRIVATE KEY"
            ) && pem.ends_with(&format!("-----END {kind}-----")),
            "请选择 OpenSSH 或 PEM 格式的 SSH 私钥，不能使用公钥"
        );
        if !text.ends_with('\n') {
            text.push('\n');
        }
        Ok(Self::load(protect(&mut text.into_bytes(), true)?, protect))
    }

    pub(super) fn open(&self) -> Result<String> {
        Ok(String::from_utf8((self.protect)(
            &mut self.sealed.clone(),
            false,
        )?)?)
    }

    // OpenSSH needs a file for -i. The caller owns it only until Git exits.
    pub(super) fn for_git(&self) -> Result<tempfile::TempPath> {
        let mut file = NamedTempFile::new()?;
        #[cfg(windows)]
        {
            use std::os::windows::process::CommandExt;
            let owner = format!(
                "{}\\{}:F",
                std::env::var("USERDOMAIN")?,
                std::env::var("USERNAME")?
            );
            let acl = Command::new(
                PathBuf::from(std::env::var_os("SystemRoot").context("Windows 目录不可用")?)
                    .join("System32")
                    .join("icacls.exe"),
            )
            .arg(file.path())
            .args(["/inheritance:r", "/grant:r", &owner])
            .creation_flags(0x08000000)
            .output()?;
            ensure!(acl.status.success(), "无法设置 SSH 私钥的本机访问权限");
        }
        let key = self.open()?;
        // macOS OpenSSH rejects CRLF in keys synced from Windows.
        #[cfg(target_os = "macos")]
        let key = key.replace("\r\n", "\n");
        file.write_all(key.as_bytes())?;
        Ok(file.into_temp_path())
    }
}

impl Account {
    pub(super) fn prepare_ssh(
        &mut self,
        old: Option<&Account>,
        picked: Option<&Path>,
        protect: Protect,
    ) -> Result<bool> {
        if self.ssh_key.is_empty() {
            self.managed_ssh = old.and_then(|a| a.managed_ssh.clone());
            return Ok(false);
        }
        if self.vault_bucket.is_empty() || !matches!(self.provider.as_str(), "github" | "gitlab") {
            return Ok(false);
        }
        if let Some(path) = picked.filter(|p| *p == Path::new(&self.ssh_key)) {
            let text = fs::read_to_string(path).context("无法读取所选 SSH 私钥")?;
            self.managed_ssh = Some(ManagedKey::seal(text, protect)?);
            self.ssh_key.clear();
            return Ok(true);
        }
        ensure!(
            old.is_some_and(|a| a.ssh_key == self.ssh_key),
            "请点击「选择私钥」指定文件"
        );
        Ok(false)
    }

    pub(super) fn save_ssh(&self, db: &Connection) -> Result<()> {
        if let Some(key) = &self.managed_ssh {
            db.execute(
                "INSERT OR REPLACE INTO git_ssh_keys(account,secret) VALUES(?,?)",
                params![self.id, key.sealed],
            )?;
        } else {
            db.execute("DELETE FROM git_ssh_keys WHERE account=?", [&self.id])?;
        }
        Ok(())
    }
}

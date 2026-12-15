use anyhow::{anyhow, bail, ensure, Context, Result};
use hmac::{Hmac, Mac};
use reqwest::{
    blocking::{Body, Client, Response},
    Method, Url,
};
use serde::{Deserialize, Serialize};
use sha2::{Digest, Sha256};
use std::{collections::BTreeMap, fs::File, io::Read, path::Path, time::Duration};

#[derive(Deserialize, Serialize, Clone)]
#[serde(rename_all = "camelCase")]
pub struct Config {
    pub bucket: String,
    pub region: String,
    pub endpoint: String,
    pub key_id: String,
    #[serde(skip_serializing)]
    pub secret: String,
}

#[derive(Clone)]
pub struct Oss {
    pub cfg: Config,
    base: String,
    http: Client,
}
#[derive(Default, Deserialize)]
#[serde(default, rename_all = "PascalCase")]
pub struct Object {
    pub key: String,
    pub version_id: String,
    pub last_modified: String,
    pub size: u64,
    #[serde(rename = "ETag")]
    pub etag: String,
    pub is_latest: bool,
}
#[derive(Deserialize, Default)]
#[serde(rename_all = "PascalCase", default)]
struct Page {
    contents: Vec<Object>,
    version: Vec<Object>,
    is_truncated: bool,
    next_continuation_token: String,
    next_key_marker: String,
    next_version_id_marker: String,
}
#[derive(Deserialize, Default)]
#[serde(rename_all = "PascalCase", default)]
struct Info {
    code: String,
    message: String,
    status: String,
    upload_id: String,
}
fn encode(value: &str, path: bool) -> String {
    use std::fmt::Write;
    let mut s = String::new();
    for b in value.bytes() {
        if b.is_ascii_alphanumeric() || b"-._~".contains(&b) || (path && b == b'/') {
            s.push(b as char)
        } else {
            write!(s, "%{b:02X}").unwrap()
        }
    }
    s
}
fn mac(key: &[u8], s: &str) -> Vec<u8> {
    let mut h = Hmac::<Sha256>::new_from_slice(key).unwrap();
    h.update(s.as_bytes());
    h.finalize().into_bytes().to_vec()
}
fn xml<T: serde::de::DeserializeOwned>(res: Response) -> Result<T> {
    Ok(quick_xml::de::from_reader(std::io::BufReader::new(res))?)
}
fn version(res: Response) -> Result<String> {
    let v = res
        .headers()
        .get("x-oss-version-id")
        .context("未收到 OSS 版本号，请确认已开启版本控制")?
        .to_str()?
        .to_string();
    ensure!(!v.is_empty() && v != "null", "请启用 OSS 版本控制");
    Ok(v)
}
impl Oss {
    pub fn new(mut cfg: Config) -> Result<Self> {
        for x in [
            &mut cfg.bucket,
            &mut cfg.region,
            &mut cfg.endpoint,
            &mut cfg.key_id,
            &mut cfg.secret,
        ] {
            *x = x.trim().to_owned()
        }
        for s in [&cfg.bucket, &cfg.region] {
            ensure!(
                !s.is_empty()
                    && s.bytes()
                        .all(|c| c.is_ascii_lowercase() || c.is_ascii_digit() || c == b'-'),
                "Bucket 或地域格式不正确"
            )
        }
        ensure!(
            !cfg.key_id.is_empty() && !cfg.secret.is_empty(),
            "请填写凭据"
        );
        let host = format!("oss-{}.aliyuncs.com", cfg.region);
        let endpoint = cfg
            .endpoint
            .trim_end_matches('/')
            .trim_start_matches("https://");
        let base = if endpoint.is_empty() || endpoint == host {
            format!("https://{}.{}", cfg.bucket, host)
        } else {
            ensure!(
                endpoint
                    .bytes()
                    .all(|c| c.is_ascii_alphanumeric() || b".-".contains(&c)),
                "请填 HTTPS 域名，不含路径"
            );
            format!("https://{endpoint}")
        };
        Url::parse(&base)?;
        let http = Client::builder()
            .https_only(true)
            .connect_timeout(Duration::from_secs(12))
            .timeout(Duration::from_secs(300))
            .redirect(reqwest::redirect::Policy::none())
            .build()?;
        Ok(Self { cfg, base, http })
    }
    // OSS V4 signs the bucket even when the endpoint is a CNAME.
    fn send(
        &self,
        method: Method,
        key: &str,
        query: &[(&str, &str)],
        body: Option<Body>,
        copy: Option<&str>,
    ) -> Result<Response> {
        let now = chrono::Utc::now().format("%Y%m%dT%H%M%SZ").to_string();
        let day = &now[..8];
        let cfg = &self.cfg;
        let uri = encode(key, true);
        let mut qs = query
            .iter()
            .map(|(n, v)| {
                if v.is_empty() {
                    encode(n, false)
                } else {
                    format!("{}={}", encode(n, false), encode(v, false))
                }
            })
            .collect::<Vec<_>>();
        qs.sort();
        let qs = qs.join("&");
        let mut url = format!("{}/{uri}", self.base);
        if !qs.is_empty() {
            url.push('?');
            url.push_str(&qs)
        }
        let mut headers = BTreeMap::new();
        if let Some(c) = copy {
            headers.insert("x-oss-copy-source", c);
        }
        headers.insert("x-oss-content-sha256", "UNSIGNED-PAYLOAD");
        headers.insert("x-oss-date", now.as_str());
        if method == Method::PUT
            && (key.starts_with(".yunxia/drafts/") || key.starts_with(".yunxia/accounts/"))
        {
            headers.insert("x-oss-object-acl", "private");
        }
        let canonical = headers
            .iter()
            .map(|(k, v)| format!("{k}:{v}\n"))
            .collect::<String>();
        let request = format!(
            "{method}\n/{}/{uri}\n{qs}\n{canonical}\n\nUNSIGNED-PAYLOAD",
            cfg.bucket
        );
        let scope = format!("{day}/{}/oss/aliyun_v4_request", cfg.region);
        let string = format!(
            "OSS4-HMAC-SHA256\n{now}\n{scope}\n{:x}",
            Sha256::digest(request.as_bytes())
        );
        let mut sk = format!("aliyun_v4{}", cfg.secret).into_bytes();
        for s in [day, cfg.region.as_str(), "oss", "aliyun_v4_request"] {
            sk = mac(&sk, s)
        }
        let auth = format!(
            "OSS4-HMAC-SHA256 Credential={}/{scope},Signature={}",
            cfg.key_id,
            hex::encode(mac(&sk, &string))
        );
        let mut req = self
            .http
            .request(method, &url)
            .header("Authorization", auth);
        for (k, v) in headers {
            req = req.header(k, v)
        }
        if let Some(data) = body {
            req = req.body(data)
        }
        let resp = req
            .send()
            .map_err(|e| anyhow!("OSS 连接失败：{}", e.without_url()))?;
        let status = resp.status();
        if !status.is_success() {
            let info = xml::<Info>(resp).unwrap_or_default();
            bail!("OSS {status} {} {}", info.code, info.message)
        }
        Ok(resp)
    }
    // Credential requests always go straight to OSS, even when files use a custom domain.
    pub(crate) fn credential_store(mut self) -> Self {
        self.base = format!("https://{}.oss-{}.aliyuncs.com", self.cfg.bucket, self.cfg.region);
        self
    }
    pub(crate) fn require_private(&self) -> Result<()> {
        #[derive(Deserialize)]
        struct Policy {
            #[serde(rename = "AccessControlList")]
            acl: Acl,
        }
        #[derive(Deserialize)]
        struct Acl {
            #[serde(rename = "Grant")]
            grant: String,
        }
        let policy: Policy = xml(self.send(Method::GET, "", &[("acl", "")], None, None)?)?;
        ensure!(policy.acl.grant == "private", "凭据同步仅支持私有桶");
        Ok(())
    }
    pub fn check(&self) -> Result<()> {
        let r: Info = xml(self.send(Method::GET, "", &[("versioning", "")], None, None)?)?;
        ensure!(
            r.status == "Enabled",
            "请在 OSS 控制台为此 Bucket 启用版本控制"
        );
        Ok(())
    }
    pub fn get(&self, key: &str, id: &str) -> Result<Response> {
        let q = [("versionId", id)];
        self.send(
            Method::GET,
            key,
            if id.is_empty() { &[] } else { &q },
            None,
            None,
        )
    }
    pub fn put(&self, key: &str, bytes: Vec<u8>) -> Result<String> {
        version(self.send(Method::PUT, key, &[], Some(bytes.into()), None)?)
    }
    pub fn delete(&self, key: &str) -> Result<String> {
        version(self.send(Method::DELETE, key, &[], None, None)?)
    }
    pub fn copy(&self, src: &str, dst: &str, id: &str) -> Result<String> {
        let from = format!(
            "/{}/{}?versionId={}",
            self.cfg.bucket,
            encode(src, true),
            encode(id, false)
        );
        version(self.send(
            Method::PUT,
            dst,
            &[],
            Some(Body::from(Vec::new())),
            Some(&from),
        )?)
    }
    pub fn list(&self, prefix: &str, mut consumer: impl FnMut(Object) -> Result<()>) -> Result<()> {
        let mut token = String::new();
        loop {
            let mut q = vec![("list-type", "2"), ("prefix", prefix), ("max-keys", "1000")];
            if !token.is_empty() {
                q.push(("continuation-token", &token))
            }
            let p: Page = xml(self.send(Method::GET, "", &q, None, None)?)?;
            for x in p.contents {
                consumer(x)?
            }
            if !p.is_truncated {
                break;
            }
            ensure!(!p.next_continuation_token.is_empty(), "清单分页异常");
            token = p.next_continuation_token;
        }
        Ok(())
    }
    pub fn versions(
        &self,
        prefix: &str,
        mut consumer: impl FnMut(Object) -> Result<()>,
    ) -> Result<()> {
        let (mut key, mut marker) = (String::new(), String::new());
        loop {
            let mut q = vec![("versions", ""), ("prefix", prefix), ("max-keys", "1000")];
            if !key.is_empty() {
                q.push(("key-marker", &key))
            }
            if !marker.is_empty() {
                q.push(("version-id-marker", &marker))
            }
            let p: Page = xml(self.send(Method::GET, "", &q, None, None)?)?;
            for x in p.version {
                consumer(x)?
            }
            if !p.is_truncated || (p.next_key_marker != prefix && !prefix.ends_with('/')) {
                break;
            }
            ensure!(!p.next_key_marker.is_empty(), "版本清单分页异常");
            key = p.next_key_marker;
            marker = p.next_version_id_marker;
        }
        Ok(())
    }
    pub fn upload(&self, key: &str, path: &Path) -> Result<String> {
        let mut file = File::open(path)?;
        let len = file.metadata()?.len();
        if len <= 32 * 1024 * 1024 {
            return version(self.send(
                Method::PUT,
                key,
                &[],
                Some(Body::sized(file, len)),
                None,
            )?);
        }
        let init: Info = xml(self.send(
            Method::POST,
            key,
            &[("uploads", "")],
            Some(Vec::new().into()),
            None,
        )?)?;
        let id = init.upload_id;
        ensure!(!id.is_empty(), "未能初始化分片上传");
        let result = (|| {
            let chunk = (16 * 1024 * 1024).max(len.div_ceil(10000));
            let mut out = String::from("<CompleteMultipartUpload>");
            for i in 1..=len.div_ceil(chunk) {
                let mut buf = Vec::new();
                file.by_ref().take(chunk).read_to_end(&mut buf)?;
                ensure!(
                    buf.len() as u64 == chunk.min(len - (i - 1) * chunk),
                    "文件写入中，请稍后重试"
                );
                let part = self.send(
                    Method::PUT,
                    key,
                    &[("partNumber", &i.to_string()), ("uploadId", &id)],
                    Some(buf.into()),
                    None,
                )?;
                let etag = part
                    .headers()
                    .get("etag")
                    .context("分片缺少 ETag")?
                    .to_str()?;
                out.push_str(&format!(
                    "<Part><PartNumber>{i}</PartNumber><ETag>{etag}</ETag></Part>"
                ));
            }
            out.push_str("</CompleteMultipartUpload>");
            version(self.send(
                Method::POST,
                key,
                &[("uploadId", &id)],
                Some(out.into()),
                None,
            )?)
        })();
        if result.is_err() {
            let _ = self.send(Method::DELETE, key, &[("uploadId", &id)], None, None);
        }
        result
    }
}

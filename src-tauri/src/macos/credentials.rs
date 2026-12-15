use anyhow::{Context, Result};
use ring::{
    aead::{Aad, LessSafeKey, Nonce, UnboundKey, AES_256_GCM, NONCE_LEN},
    rand::{SecureRandom, SystemRandom},
};
use security_framework::passwords::{generic_password, set_generic_password, PasswordOptions};
use security_framework_sys::base::errSecItemNotFound;
use std::sync::Mutex;

const SERVICE: &str = "cn.yunxia.drive";
const ACCOUNT: &str = "local-credentials";
static KEY: Mutex<Option<LessSafeKey>> = Mutex::new(None);

// Keychain holds the key. The bucket files and Git database only hold sealed data.
pub fn protect(bytes: &mut [u8], encrypt: bool) -> Result<Vec<u8>> {
    let rng = SystemRandom::new();
    let mut cached = KEY.lock().unwrap();
    if cached.is_none() {
        let options = PasswordOptions::new_generic_password(SERVICE, ACCOUNT);
        let key = match generic_password(options) {
            Ok(key) => key,
            Err(e) if encrypt && e.code() == errSecItemNotFound => {
                let mut key = vec![0; AES_256_GCM.key_len()];
                rng.fill(&mut key)?;
                set_generic_password(SERVICE, ACCOUNT, &key)?;
                key
            }
            Err(e) => return Err(e).context("无法从钥匙串读取云匣密钥"),
        };
        *cached = Some(LessSafeKey::new(UnboundKey::new(&AES_256_GCM, &key)?));
    }
    let key = cached.as_ref().unwrap();
    if encrypt {
        let mut nonce = [0; NONCE_LEN];
        rng.fill(&mut nonce)?;
        let mut sealed = bytes.to_vec();
        key.seal_in_place_append_tag(
            Nonce::assume_unique_for_key(nonce),
            Aad::empty(),
            &mut sealed,
        )?;
        sealed.extend_from_slice(&nonce);
        Ok(sealed)
    } else {
        let (sealed, nonce) = bytes
            .split_last_chunk_mut::<NONCE_LEN>()
            .context("本机凭据不完整")?;
        let nonce = Nonce::assume_unique_for_key(*nonce);
        Ok(key.open_in_place(nonce, Aad::empty(), sealed)?.to_vec())
    }
}

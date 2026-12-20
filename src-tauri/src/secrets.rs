use std::collections::HashMap;
use std::fs;
use std::io::ErrorKind;
use std::path::{Path, PathBuf};
use std::sync::Mutex;

use aes_gcm::aead::{Aead, KeyInit};
use aes_gcm::{Aes256Gcm, Nonce};
use base64::engine::general_purpose::STANDARD as B64;
use base64::Engine;
use rand::RngCore;
use tracing::warn;

use crate::error::{AppError, AppResult};

pub const KEYRING_SERVICE: &str = "stackdock";

pub const BACKEND_OS_KEYRING: &str = "os-keyring";
pub const BACKEND_ENCRYPTED_FILE: &str = "aes-256-gcm-file";
pub const BACKEND_MEMORY: &str = "in-memory";

pub trait SecretStore: Send + Sync {
    /// Only a confirmed absence is Ok(None). Mutations must propagate read errors.
    fn try_get(&self, key: &str) -> AppResult<Option<String>>;

    /// Best-effort lookup for optional references and availability checks.
    fn get(&self, key: &str) -> Option<String> {
        self.try_get(key).unwrap_or_else(|err| {
            warn!("Failed to read secret: {err}");
            None
        })
    }

    /// Persists a secret and returns the identifier of the backend that stored it
    /// (e.g. `os-keyring`, `aes-256-gcm-file`, or `in-memory`).
    fn set(&self, key: &str, value: &str) -> AppResult<&'static str>;
    fn delete(&self, key: &str) -> AppResult<()>;

    /// Capture the previous value on the same backend that receives the write.
    fn replace(
        &self,
        key: &str,
        value: &str,
        _prior_backend: Option<&str>,
    ) -> AppResult<(&'static str, Option<String>)> {
        let previous = self.try_get(key)?;
        Ok((self.set(key, value)?, previous))
    }

    /// Remove any superseded copy only after metadata persistence succeeds.
    fn finish_write(&self, _key: &str, _backend: &str) {}

    fn restore(&self, key: &str, _backend: &str, previous: Option<&str>) -> AppResult<()> {
        match previous {
            Some(old) => self.set(key, old).map(|_| ()),
            None => self.delete(key),
        }
    }
}

/// Primary credential store backed by the OS native keyring (Windows Credential Manager,
/// macOS Keychain, Linux Secret Service) with an AES-256-GCM encrypted file fallback (`vault.enc`).
///
/// Security note: When the OS keyring is unavailable (for example in headless Linux containers),
/// the fallback stores its symmetric key in `.vault.key` inside `data_dir` (0600 on Unix). That
/// keeps secrets out of plaintext SQLite and preserves availability, but does not offer OS-level
/// keychain isolation against another process running as the same OS user.
pub struct KeyringSecretStore {
    data_dir: PathBuf,
    vault_lock: Mutex<()>,
    use_os_keyring: bool,
}

impl KeyringSecretStore {
    pub fn new(data_dir: PathBuf) -> Self {
        Self {
            data_dir,
            vault_lock: Mutex::new(()),
            use_os_keyring: true,
        }
    }

    #[cfg(test)]
    pub fn new_file_fallback_only(data_dir: PathBuf) -> Self {
        Self {
            data_dir,
            vault_lock: Mutex::new(()),
            use_os_keyring: false,
        }
    }

    fn key_path(&self) -> PathBuf {
        self.data_dir.join(".vault.key")
    }

    fn vault_path(&self) -> PathBuf {
        self.data_dir.join("vault.enc")
    }

    fn write_restricted(path: &Path, data: &[u8]) -> AppResult<()> {
        if let Some(parent) = path.parent() {
            fs::create_dir_all(parent).map_err(|e| {
                AppError::Internal(crate::tf!(
                    "创建凭据目录失败：{e}",
                    "Failed to create vault directory: {e}"
                ))
            })?;
        }
        let mut tmp_os = path.as_os_str().to_os_string();
        tmp_os.push(".tmp");
        let tmp_path = PathBuf::from(tmp_os);
        fs::write(&tmp_path, data).map_err(|e| {
            AppError::Internal(crate::tf!(
                "写入本地加密凭据文件失败：{e}",
                "Failed to write encrypted vault file: {e}"
            ))
        })?;
        #[cfg(unix)]
        {
            use std::os::unix::fs::PermissionsExt;
            let _ = fs::set_permissions(&tmp_path, fs::Permissions::from_mode(0o600));
        }
        fs::rename(&tmp_path, path).map_err(|e| {
            AppError::Internal(crate::tf!(
                "更新本地加密凭据文件失败：{e}",
                "Failed to replace encrypted vault file: {e}"
            ))
        })?;
        Ok(())
    }

    fn load_or_create_key(&self) -> AppResult<[u8; 32]> {
        fs::create_dir_all(&self.data_dir).map_err(|e| {
            AppError::Internal(crate::tf!(
                "创建数据目录失败：{e}",
                "Failed to create data directory: {e}"
            ))
        })?;
        let kp = self.key_path();
        match fs::read_to_string(&kp) {
            Ok(raw) => {
                let bytes = B64.decode(raw.trim()).map_err(|e| {
                    AppError::Internal(crate::tf!(
                        "本地凭据密钥文件损坏：{e}",
                        "Corrupted local vault key file: {e}"
                    ))
                })?;
                if bytes.len() != 32 {
                    return Err(AppError::Internal(
                        crate::i18n::tr(
                            "本地凭据密钥长度异常，请检查 .vault.key",
                            "Invalid local vault key length; please check .vault.key",
                        )
                        .into(),
                    ));
                }
                let mut out = [0u8; 32];
                out.copy_from_slice(&bytes);
                Ok(out)
            }
            Err(err) if err.kind() == ErrorKind::NotFound => {
                let mut key = [0u8; 32];
                rand::thread_rng().fill_bytes(&mut key);
                let encoded = B64.encode(key);
                Self::write_restricted(&kp, encoded.as_bytes())?;
                Ok(key)
            }
            Err(err) => Err(AppError::Internal(crate::tf!(
                "读取本地凭据密钥失败：{err}",
                "Failed to read local vault key: {err}"
            ))),
        }
    }

    fn load_vault(&self) -> AppResult<HashMap<String, String>> {
        let vp = self.vault_path();
        let blob = match fs::read(&vp) {
            Ok(b) => b,
            Err(err) if err.kind() == ErrorKind::NotFound => return Ok(HashMap::new()),
            Err(err) => {
                return Err(AppError::Internal(crate::tf!(
                    "读取本地凭据库失败：{err}",
                    "Failed to read local vault: {err}"
                )));
            }
        };
        if blob.len() <= 12 {
            return Err(AppError::Internal(
                crate::i18n::tr(
                    "本地凭据库文件损坏（长度不足）",
                    "Corrupted local vault file (truncated)",
                )
                .into(),
            ));
        }
        let key = self.load_or_create_key()?;
        let cipher = Aes256Gcm::new_from_slice(&key).map_err(|e| {
            AppError::Internal(crate::tf!(
                "初始化 AES-256-GCM 失败：{e}",
                "Failed to initialize AES-256-GCM: {e}"
            ))
        })?;
        let nonce = Nonce::from_slice(&blob[..12]);
        let plain = cipher.decrypt(nonce, &blob[12..]).map_err(|_| {
            AppError::Internal(
                crate::i18n::tr(
                    "解密本地凭据库失败，密钥可能不匹配",
                    "Failed to decrypt local vault; key may not match",
                )
                .into(),
            )
        })?;
        serde_json::from_slice(&plain).map_err(|e| {
            AppError::Internal(crate::tf!(
                "解析本地凭据库内容失败：{e}",
                "Failed to parse local vault contents: {e}"
            ))
        })
    }

    fn save_vault(&self, map: &HashMap<String, String>) -> AppResult<()> {
        let key = self.load_or_create_key()?;
        let cipher = Aes256Gcm::new_from_slice(&key).map_err(|e| {
            AppError::Internal(crate::tf!(
                "初始化 AES-256-GCM 失败：{e}",
                "Failed to initialize AES-256-GCM: {e}"
            ))
        })?;
        let plain = serde_json::to_vec(map)?;
        let mut nonce_bytes = [0u8; 12];
        rand::thread_rng().fill_bytes(&mut nonce_bytes);
        let nonce = Nonce::from_slice(&nonce_bytes);
        let ciphertext = cipher.encrypt(nonce, plain.as_ref()).map_err(|_| {
            AppError::Internal(
                crate::i18n::tr("加密本地凭据库失败", "Failed to encrypt local vault").into(),
            )
        })?;
        let mut out = Vec::with_capacity(12 + ciphertext.len());
        out.extend_from_slice(&nonce_bytes);
        out.extend_from_slice(&ciphertext);
        Self::write_restricted(&self.vault_path(), &out)
    }
    fn keyring_error(err: keyring::Error) -> AppError {
        AppError::Internal(crate::tf!(
            "系统凭据库操作失败：{err}",
            "System keyring operation failed: {err}"
        ))
    }

    fn file_value(&self, key: &str) -> AppResult<Option<String>> {
        let _guard = self.vault_lock.lock().unwrap_or_else(|p| p.into_inner());
        Ok(self.load_vault()?.remove(key))
    }

    fn update_file(&self, key: &str, value: Option<&str>) -> AppResult<Option<String>> {
        let _guard = self.vault_lock.lock().unwrap_or_else(|p| p.into_inner());
        let mut map = self.load_vault()?;
        let previous = match value {
            Some(value) => map.insert(key.into(), value.into()),
            None => map.remove(key),
        };
        if value.is_some() || previous.is_some() {
            self.save_vault(&map)?;
        }
        Ok(previous)
    }

    fn delete_os(key: &str) -> AppResult<()> {
        match keyring::Entry::new(KEYRING_SERVICE, key).and_then(|entry| entry.delete_credential())
        {
            Ok(()) | Err(keyring::Error::NoEntry) => Ok(()),
            Err(err) => Err(Self::keyring_error(err)),
        }
    }
}

impl SecretStore for KeyringSecretStore {
    fn try_get(&self, key: &str) -> AppResult<Option<String>> {
        if self.use_os_keyring {
            match keyring::Entry::new(KEYRING_SERVICE, key).and_then(|entry| entry.get_password()) {
                Ok(secret) => return Ok(Some(secret)),
                Err(keyring::Error::NoEntry) => {}
                Err(err) => {
                    return self
                        .file_value(key)?
                        .map(Some)
                        .ok_or_else(|| Self::keyring_error(err))
                }
            }
        }
        self.file_value(key)
    }

    fn set(&self, key: &str, value: &str) -> AppResult<&'static str> {
        let (backend, _) = self.replace(key, value, None)?;
        self.finish_write(key, backend);
        Ok(backend)
    }

    fn replace(
        &self,
        key: &str,
        value: &str,
        prior_backend: Option<&str>,
    ) -> AppResult<(&'static str, Option<String>)> {
        if self.use_os_keyring {
            let os = keyring::Entry::new(KEYRING_SERVICE, key).and_then(|entry| {
                let previous = match entry.get_password() {
                    Ok(old) => Some(old),
                    Err(keyring::Error::NoEntry) => None,
                    Err(err) => return Err(err),
                };
                Ok((entry, previous))
            });
            match os {
                Ok((entry, previous)) => match entry.set_password(value) {
                    Ok(()) => return Ok((BACKEND_OS_KEYRING, previous)),
                    Err(err) if previous.is_some() => return Err(Self::keyring_error(err)),
                    Err(err) => warn!("OS keyring write failed ({err}); using file fallback"),
                },
                // An inaccessible keyring must never shadow an existing OS
                // credential with a file update that disappears when it unlocks.
                Err(
                    err @ (keyring::Error::NoStorageAccess(_) | keyring::Error::PlatformFailure(_)),
                ) if prior_backend != Some(BACKEND_OS_KEYRING) => {
                    warn!("OS keyring unavailable ({err}); using file fallback");
                }
                Err(err) => return Err(Self::keyring_error(err)),
            }
        }
        Ok((BACKEND_ENCRYPTED_FILE, self.update_file(key, Some(value))?))
    }

    fn finish_write(&self, key: &str, backend: &str) {
        if backend == BACKEND_OS_KEYRING && self.vault_path().exists() {
            if let Err(err) = self.update_file(key, None) {
                warn!("Failed to remove superseded file credential: {err}");
            }
        }
    }

    fn restore(&self, key: &str, backend: &str, previous: Option<&str>) -> AppResult<()> {
        if backend == BACKEND_ENCRYPTED_FILE {
            return self.update_file(key, previous).map(|_| ());
        }
        match previous {
            Some(old) => keyring::Entry::new(KEYRING_SERVICE, key)
                .and_then(|entry| entry.set_password(old))
                .map_err(Self::keyring_error),
            None => Self::delete_os(key),
        }
    }

    fn delete(&self, key: &str) -> AppResult<()> {
        if self.use_os_keyring {
            if let Err(err) = Self::delete_os(key) {
                // A file-only credential must remain removable on a host
                // without access to a system keyring.
                if self.file_value(key)?.is_none() {
                    return Err(err);
                }
                warn!("Could not check the OS keyring while deleting a file credential: {err}");
            }
        }
        self.update_file(key, None).map(|_| ())
    }
}

/// Ephemeral thread-safe secret store for automated unit/integration tests.
#[derive(Default)]
pub struct InMemorySecretStore {
    map: Mutex<HashMap<String, String>>,
}

impl InMemorySecretStore {
    pub fn new() -> Self {
        Self::default()
    }
}

impl SecretStore for InMemorySecretStore {
    fn try_get(&self, key: &str) -> AppResult<Option<String>> {
        Ok(self
            .map
            .lock()
            .unwrap_or_else(|poisoned| poisoned.into_inner())
            .get(key)
            .cloned())
    }

    fn set(&self, key: &str, value: &str) -> AppResult<&'static str> {
        let mut m = self
            .map
            .lock()
            .unwrap_or_else(|poisoned| poisoned.into_inner());
        m.insert(key.to_string(), value.to_string());
        Ok(BACKEND_MEMORY)
    }

    fn delete(&self, key: &str) -> AppResult<()> {
        let mut m = self
            .map
            .lock()
            .unwrap_or_else(|poisoned| poisoned.into_inner());
        m.remove(key);
        Ok(())
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn in_memory_secret_store_recovers_after_mutex_poison() {
        let store = std::sync::Arc::new(InMemorySecretStore::new());
        store.set("API_KEY", "before").unwrap();

        let store_clone = store.clone();
        let _ = std::thread::spawn(move || {
            let _guard = store_clone.map.lock().unwrap();
            panic!("simulated thread panic while holding secret lock");
        })
        .join();

        assert_eq!(store.get("API_KEY").as_deref(), Some("before"));
        store.set("API_KEY", "after").unwrap();
        assert_eq!(store.get("API_KEY").as_deref(), Some("after"));
        store.delete("API_KEY").unwrap();
        assert_eq!(store.get("API_KEY"), None);
    }
}

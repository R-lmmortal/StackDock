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
use tracing::{debug, warn};

use crate::error::{AppError, AppResult};

pub const KEYRING_SERVICE: &str = "stackdock";

pub const BACKEND_OS_KEYRING: &str = "os-keyring";
pub const BACKEND_ENCRYPTED_FILE: &str = "aes-256-gcm-file";
pub const BACKEND_MEMORY: &str = "in-memory";

pub trait SecretStore: Send + Sync {
    fn get(&self, key: &str) -> Option<String>;
    /// Persists a secret and returns the identifier of the backend that stored it
    /// (e.g. `os-keyring`, `aes-256-gcm-file`, or `in-memory`).
    fn set(&self, key: &str, value: &str) -> AppResult<&'static str>;
    fn delete(&self, key: &str) -> AppResult<()>;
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
}

impl SecretStore for KeyringSecretStore {
    fn get(&self, key: &str) -> Option<String> {
        if self.use_os_keyring {
            if let Ok(entry) = keyring::Entry::new(KEYRING_SERVICE, key) {
                if let Ok(secret) = entry.get_password() {
                    return Some(secret);
                }
            }
        }
        let _g = self
            .vault_lock
            .lock()
            .unwrap_or_else(|poisoned| poisoned.into_inner());
        match self.load_vault() {
            Ok(map) => map.get(key).cloned(),
            Err(err) => {
                warn!("Failed to read fallback encrypted vault for {key}: {err}");
                None
            }
        }
    }

    fn set(&self, key: &str, value: &str) -> AppResult<&'static str> {
        if self.use_os_keyring {
            match keyring::Entry::new(KEYRING_SERVICE, key) {
                Ok(entry) => match entry.set_password(value) {
                    Ok(()) => {
                        let _g = self
                            .vault_lock
                            .lock()
                            .unwrap_or_else(|poisoned| poisoned.into_inner());
                        if self.vault_path().exists() {
                            if let Ok(mut map) = self.load_vault() {
                                if map.remove(key).is_some() {
                                    let _ = self.save_vault(&map);
                                }
                            }
                        }
                        return Ok(BACKEND_OS_KEYRING);
                    }
                    Err(err) => {
                        warn!(
                            "OS keyring write failed for {key} ({err}); using AES-256-GCM fallback"
                        );
                    }
                },
                Err(err) => {
                    warn!("OS keyring init failed for {key} ({err}); using AES-256-GCM fallback");
                }
            }
        }

        let _g = self
            .vault_lock
            .lock()
            .unwrap_or_else(|poisoned| poisoned.into_inner());
        let mut map = self.load_vault()?;
        map.insert(key.to_string(), value.to_string());
        self.save_vault(&map)?;
        Ok(BACKEND_ENCRYPTED_FILE)
    }

    fn delete(&self, key: &str) -> AppResult<()> {
        if self.use_os_keyring {
            if let Ok(entry) = keyring::Entry::new(KEYRING_SERVICE, key) {
                if let Err(err) = entry.delete_credential() {
                    debug!("Keyring delete ignored for {key}: {err}");
                }
            }
        }
        let _g = self
            .vault_lock
            .lock()
            .unwrap_or_else(|poisoned| poisoned.into_inner());
        if self.vault_path().exists() {
            let mut map = self.load_vault()?;
            if map.remove(key).is_some() {
                self.save_vault(&map)?;
            }
        }
        Ok(())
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
    fn get(&self, key: &str) -> Option<String> {
        self.map
            .lock()
            .unwrap_or_else(|poisoned| poisoned.into_inner())
            .get(key)
            .cloned()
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

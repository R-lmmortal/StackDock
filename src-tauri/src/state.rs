use std::path::PathBuf;
use std::sync::{Arc, Mutex};
use std::time::Instant;

use serde_json::Value;

use crate::db::Database;
use crate::error::AppResult;
use crate::process::ProcessManager;
use crate::secrets::{KeyringSecretStore, SecretStore};

pub type EventEmitter = Box<dyn Fn(&str, Value) + Send + Sync>;
type SharedEmitter = Arc<dyn Fn(&str, Value) + Send + Sync>;

pub struct AppState {
    #[cfg(target_os = "macos")]
    pub mcp: crate::mcp::Server,
    pub db: Arc<Database>,
    pub secrets: Arc<dyn SecretStore>,
    pub processes: Arc<ProcessManager>,
    pub data_dir: PathBuf,
    pub started_at: Instant,
    emitter: Mutex<Option<SharedEmitter>>,
}

impl AppState {
    pub fn open_default(data_dir: PathBuf) -> AppResult<Arc<Self>> {
        let db = Arc::new(Database::open(&data_dir.join("data.db"))?);
        let secrets: Arc<dyn SecretStore> = Arc::new(KeyringSecretStore::new(data_dir.clone()));
        Ok(Self::with_parts(db, secrets, data_dir))
    }

    pub fn with_parts(
        db: Arc<Database>,
        secrets: Arc<dyn SecretStore>,
        data_dir: PathBuf,
    ) -> Arc<Self> {
        let buffer_lines = db.get_log_buffer_lines();
        let processes = ProcessManager::new(buffer_lines, data_dir.clone());
        let config =
            serde_json::from_str::<crate::process::HealthConfig>(&db.get_setting("health", ""))
                .ok()
                .filter(|cfg| cfg.valid())
                .unwrap_or_default();
        processes.configure_health(config);
        processes.set_native_console(db.get_setting("native_console", "false") == "true");
        Arc::new(Self {
            db,
            secrets,
            processes,
            data_dir,
            started_at: Instant::now(),
            #[cfg(target_os = "macos")]
            mcp: Default::default(),
            emitter: Mutex::new(None),
        })
    }

    pub fn set_emitter(&self, emitter: EventEmitter) {
        let shared: SharedEmitter = Arc::from(emitter);
        self.processes.set_emitter(Arc::clone(&shared));
        let mut g = self
            .emitter
            .lock()
            .unwrap_or_else(|poisoned| poisoned.into_inner());
        *g = Some(shared);
    }

    pub fn emit(&self, event: &str, payload: Value) {
        let cb = self
            .emitter
            .lock()
            .unwrap_or_else(|poisoned| poisoned.into_inner())
            .clone();
        if let Some(f) = cb {
            f(event, payload);
        }
    }
}

pub fn default_data_dir() -> PathBuf {
    if let Ok(over) = std::env::var("STACKDOCK_DATA_DIR") {
        if !over.trim().is_empty() {
            return PathBuf::from(over);
        }
    }
    if let Some(dirs) = directories::ProjectDirs::from("com", "venustar", "stackdock") {
        return dirs.data_local_dir().to_path_buf();
    }
    PathBuf::from(".stackdock-data")
}

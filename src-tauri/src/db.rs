use std::fs;
use std::ops::RangeInclusive;
use std::path::{Path, PathBuf};
use std::sync::{Mutex, MutexGuard};

use chrono::Utc;
use rusqlite::{params, Connection, OptionalExtension, Row, TransactionBehavior};
use serde_json::{Map, Value};
use uuid::Uuid;

use crate::error::{AppError, AppResult};
use crate::models::{
    ActivityLog, Project, ProjectCreateIn, ProjectUpdateIn, SecretEntryMeta, Service,
    ServiceCreateIn, ServiceOrderItem, ServiceUpdateIn, Toolchain, ToolchainUpsertIn,
    SERVICE_KINDS, TOOLCHAIN_KINDS,
};

pub fn utc_now_iso() -> String {
    Utc::now().to_rfc3339()
}

fn validate_toolchain_kind(raw: &str) -> AppResult<String> {
    let trimmed = raw.trim().to_ascii_lowercase();
    if TOOLCHAIN_KINDS.contains(&trimmed.as_str()) {
        Ok(trimmed)
    } else {
        Err(AppError::BadRequest(crate::tf!(
            "不支持的工具链类型：{raw}（仅允许 jdk / maven / gradle / node / python）",
            "Unsupported toolchain kind: {raw} (allowed: jdk / maven / gradle / node / python)"
        )))
    }
}

fn validate_service_kind(raw: &str) -> AppResult<String> {
    let trimmed = raw.trim().to_ascii_lowercase();
    if SERVICE_KINDS.contains(&trimmed.as_str()) {
        Ok(trimmed)
    } else {
        Err(AppError::BadRequest(crate::tf!(
            "不支持的服务类型：{raw}（仅允许 node / java_maven / java_gradle / java_jar / python / custom）",
            "Unsupported service kind: {raw} (allowed: node / java_maven / java_gradle / java_jar / python / custom)"
        )))
    }
}

fn normalize_opt_id(val: Option<String>) -> Option<String> {
    val.and_then(|s| {
        let t = s.trim().to_string();
        if t.is_empty() {
            None
        } else {
            Some(t)
        }
    })
}

fn normalize_env_json(raw: &str) -> AppResult<String> {
    let trimmed = raw.trim();
    if trimmed.is_empty() {
        return Ok("{}".to_string());
    }
    let parsed: Value = serde_json::from_str(trimmed).map_err(|e| {
        AppError::BadRequest(crate::tf!(
            "环境变量 JSON 格式无效：{e}",
            "Invalid environment JSON: {e}"
        ))
    })?;
    let obj = parsed.as_object().ok_or_else(|| {
        AppError::BadRequest(
            crate::i18n::tr(
                "环境变量必须是 JSON 对象（KEY: VALUE）",
                "Environment variables must be a JSON object (KEY: VALUE)",
            )
            .into(),
        )
    })?;
    let mut clean = Map::new();
    for (k, v) in obj {
        let key = k.trim();
        if key.is_empty() {
            continue;
        }
        let s = match v {
            Value::String(s) => s.clone(),
            Value::Null => String::new(),
            other => other.to_string(),
        };
        clean.insert(key.to_string(), Value::String(s));
    }
    Ok(serde_json::to_string(&Value::Object(clean))?)
}

fn validate_port(port: Option<u16>) -> AppResult<Option<u16>> {
    match port {
        Some(0) => Err(AppError::BadRequest(
            crate::i18n::tr(
                "端口号必须在 1 到 65535 之间",
                "Port must be between 1 and 65535",
            )
            .into(),
        )),
        other => Ok(other),
    }
}

fn row_to_toolchain(r: &Row<'_>) -> rusqlite::Result<Toolchain> {
    Ok(Toolchain {
        id: r.get(0)?,
        kind: r.get(1)?,
        name: r.get(2)?,
        version: r.get(3)?,
        home_path: r.get(4)?,
        is_default: r.get::<_, i64>(5)? != 0,
        created_at: r.get(6)?,
        updated_at: r.get(7)?,
    })
}

fn row_to_project(r: &Row<'_>) -> rusqlite::Result<Project> {
    Ok(Project {
        id: r.get(0)?,
        name: r.get(1)?,
        root_dir: r.get(2)?,
        default_jdk_id: r.get(3)?,
        default_maven_id: r.get(4)?,
        default_gradle_id: r.get(5)?,
        wait_for_port_ready: r.get::<_, i64>(6)? != 0,
        notes: r.get(7)?,
        sort_order: r.get(8)?,
        created_at: r.get(9)?,
        updated_at: r.get(10)?,
    })
}

fn row_to_service(r: &Row<'_>) -> rusqlite::Result<Service> {
    let port_i64: Option<i64> = r.get(13)?;
    Ok(Service {
        id: r.get(0)?,
        project_id: r.get(1)?,
        name: r.get(2)?,
        kind: r.get(3)?,
        root_dir: r.get(4)?,
        working_dir: r.get(5)?,
        module_name: r.get(6)?,
        command: r.get(7)?,
        pre_command: r.get(8)?,
        jdk_id: r.get(9)?,
        jvm_args: r.get(10)?,
        spring_profile: r.get(11)?,
        env_json: r.get(12)?,
        expected_port: port_i64.and_then(|p| u16::try_from(p).ok()),
        auto_start_order: r.get(14)?,
        auto_build_before_start: r.get::<_, i64>(15)? != 0,
        sort_order: r.get(16)?,
        created_at: r.get(17)?,
        updated_at: r.get(18)?,
    })
}

pub struct Database {
    conn: Mutex<Connection>,
}

enum OpenFailure {
    Corrupt(String),
    Other(AppError),
}

fn is_sqlite_corruption_error(err: &rusqlite::Error) -> bool {
    matches!(
        err.sqlite_error_code(),
        Some(rusqlite::ErrorCode::DatabaseCorrupt | rusqlite::ErrorCode::NotADatabase)
    )
}

fn map_sqlite_open_err(err: rusqlite::Error) -> OpenFailure {
    if is_sqlite_corruption_error(&err) {
        OpenFailure::Corrupt(err.to_string())
    } else {
        OpenFailure::Other(AppError::Db(err))
    }
}

fn append_path_suffix(path: &Path, suffix: &str) -> PathBuf {
    let mut os = path.as_os_str().to_os_string();
    os.push(suffix);
    PathBuf::from(os)
}

fn quarantine_corrupt_db_files(path: &Path) -> AppResult<PathBuf> {
    let base_stamp = Utc::now().format("%Y%m%dT%H%M%SZ").to_string();
    let mut suffix = format!(".corrupt-{base_stamp}");
    let mut backup = append_path_suffix(path, &suffix);
    if backup.exists() {
        let short_id = &Uuid::new_v4().to_string()[..8];
        suffix = format!(".corrupt-{base_stamp}-{short_id}");
        backup = append_path_suffix(path, &suffix);
    }

    if path.exists() {
        fs::rename(path, &backup).map_err(|e| {
            AppError::Internal(crate::tf!(
                "隔离损坏的数据库文件失败：{e}",
                "Failed to quarantine corrupted database file: {e}"
            ))
        })?;
    }

    for sidecar in ["-wal", "-shm", "-journal"] {
        let src = append_path_suffix(path, sidecar);
        if src.exists() {
            let dst = append_path_suffix(&backup, sidecar);
            if let Err(err) = fs::rename(&src, &dst) {
                tracing::warn!(
                    source = %src.display(),
                    dest = %dst.display(),
                    error = %err,
                    "failed to move corrupt SQLite sidecar file; attempting removal"
                );
                let _ = fs::remove_file(&src);
            }
        }
    }

    Ok(backup)
}

impl Database {
    fn lock_conn(&self) -> MutexGuard<'_, Connection> {
        self.conn
            .lock()
            .unwrap_or_else(|poisoned| poisoned.into_inner())
    }

    fn open_and_verify(path: &Path) -> Result<Self, OpenFailure> {
        let conn = Connection::open(path).map_err(map_sqlite_open_err)?;
        // Set busy_timeout BEFORE journal_mode=WAL so opening under brief lock contention retries.
        conn.execute_batch(
            "PRAGMA busy_timeout = 5000;
             PRAGMA journal_mode = WAL;
             PRAGMA synchronous = NORMAL;
             PRAGMA foreign_keys = ON;",
        )
        .map_err(map_sqlite_open_err)?;

        let check_rows: Vec<String> = {
            let mut stmt = conn
                .prepare("PRAGMA quick_check")
                .map_err(map_sqlite_open_err)?;
            let mapped = stmt
                .query_map([], |row| row.get::<_, String>(0))
                .map_err(map_sqlite_open_err)?;
            mapped
                .collect::<Result<Vec<_>, _>>()
                .map_err(map_sqlite_open_err)?
        };
        if check_rows.len() != 1 || !check_rows[0].eq_ignore_ascii_case("ok") {
            return Err(OpenFailure::Corrupt(check_rows.join("; ")));
        }

        let db = Self {
            conn: Mutex::new(conn),
        };
        if let Err(err) = db.migrate() {
            return match err {
                AppError::Db(ref sql_err) if is_sqlite_corruption_error(sql_err) => {
                    Err(OpenFailure::Corrupt(sql_err.to_string()))
                }
                other => Err(OpenFailure::Other(other)),
            };
        }
        Ok(db)
    }

    pub fn open(path: &Path) -> AppResult<Self> {
        if let Some(parent) = path.parent() {
            fs::create_dir_all(parent).map_err(|e| {
                AppError::Internal(crate::tf!(
                    "创建数据库目录失败：{e}",
                    "Failed to create database directory: {e}"
                ))
            })?;
        }
        match Self::open_and_verify(path) {
            Ok(db) => Ok(db),
            Err(OpenFailure::Other(err)) => Err(err),
            Err(OpenFailure::Corrupt(reason)) => {
                let backup = quarantine_corrupt_db_files(path)?;
                tracing::error!(
                    path = %path.display(),
                    backup = %backup.display(),
                    reason = %reason,
                    "SQLite database corruption detected; quarantined corrupt file and recreating database"
                );
                let db = Self::open_and_verify(path).map_err(|err| match err {
                    OpenFailure::Other(e) => e,
                    OpenFailure::Corrupt(r) => AppError::Internal(crate::tf!(
                        "重建数据库后完整性校验仍失败：{r}",
                        "Integrity check still failed after recreating database: {r}"
                    )),
                })?;
                let backup_name = backup
                    .file_name()
                    .and_then(|n| n.to_str())
                    .unwrap_or("data.db.corrupt");
                db.record_activity(
                    "warn",
                    "system",
                    &crate::tf!(
                        "检测到数据库文件损坏，已备份至 {backup_name} 并自动重建数据库",
                        "Detected corrupted database file; backed up to {backup_name} and recreated database"
                    ),
                );
                Ok(db)
            }
        }
    }

    pub fn open_in_memory() -> AppResult<Self> {
        let conn = Connection::open_in_memory()?;
        conn.execute_batch("PRAGMA foreign_keys = ON;")?;
        let db = Self {
            conn: Mutex::new(conn),
        };
        db.migrate()?;
        Ok(db)
    }

    fn migrate(&self) -> AppResult<()> {
        let mut conn = self.lock_conn();
        let tx = conn.transaction_with_behavior(TransactionBehavior::Immediate)?;
        tx.execute_batch(
            "CREATE TABLE IF NOT EXISTS settings (
                key TEXT PRIMARY KEY,
                value TEXT NOT NULL
            );

            CREATE TABLE IF NOT EXISTS secret_entries (
                key TEXT PRIMARY KEY,
                label TEXT NOT NULL DEFAULT '',
                backend TEXT NOT NULL DEFAULT 'os-keyring',
                updated_at TEXT NOT NULL
            );

            CREATE TABLE IF NOT EXISTS activity_logs (
                id INTEGER PRIMARY KEY AUTOINCREMENT,
                level TEXT NOT NULL DEFAULT 'info',
                category TEXT NOT NULL DEFAULT 'system',
                message TEXT NOT NULL,
                created_at TEXT NOT NULL
            );

            DROP TABLE IF EXISTS items;

            CREATE TABLE IF NOT EXISTS toolchains (
                id TEXT PRIMARY KEY,
                kind TEXT NOT NULL,
                name TEXT NOT NULL,
                version TEXT NOT NULL DEFAULT '',
                home_path TEXT NOT NULL,
                is_default INTEGER NOT NULL DEFAULT 0,
                created_at TEXT NOT NULL,
                updated_at TEXT NOT NULL
            );
            CREATE INDEX IF NOT EXISTS idx_toolchains_kind ON toolchains(kind);

            CREATE TABLE IF NOT EXISTS projects (
                id TEXT PRIMARY KEY,
                name TEXT NOT NULL,
                root_dir TEXT NOT NULL DEFAULT '',
                default_jdk_id TEXT REFERENCES toolchains(id) ON DELETE SET NULL,
                default_maven_id TEXT REFERENCES toolchains(id) ON DELETE SET NULL,
                default_gradle_id TEXT REFERENCES toolchains(id) ON DELETE SET NULL,
                wait_for_port_ready INTEGER NOT NULL DEFAULT 0,
                notes TEXT NOT NULL DEFAULT '',
                sort_order INTEGER NOT NULL DEFAULT 0,
                created_at TEXT NOT NULL,
                updated_at TEXT NOT NULL
            );

            CREATE TABLE IF NOT EXISTS services (
                id TEXT PRIMARY KEY,
                project_id TEXT NOT NULL REFERENCES projects(id) ON DELETE CASCADE,
                name TEXT NOT NULL,
                kind TEXT NOT NULL,
                root_dir TEXT NOT NULL,
                working_dir TEXT NOT NULL,
                module_name TEXT NOT NULL DEFAULT '',
                command TEXT NOT NULL,
                pre_command TEXT NOT NULL DEFAULT '',
                jdk_id TEXT REFERENCES toolchains(id) ON DELETE SET NULL,
                jvm_args TEXT NOT NULL DEFAULT '',
                spring_profile TEXT NOT NULL DEFAULT '',
                env_json TEXT NOT NULL DEFAULT '{}',
                expected_port INTEGER,
                auto_start_order INTEGER NOT NULL DEFAULT 0,
                auto_build_before_start INTEGER NOT NULL DEFAULT 0,
                sort_order INTEGER NOT NULL DEFAULT 0,
                created_at TEXT NOT NULL,
                updated_at TEXT NOT NULL
            );
            CREATE INDEX IF NOT EXISTS idx_services_project ON services(project_id, sort_order);",
        )?;

        // Ensure `backend` column exists for older secret_entries schemas
        let has_backend_col = {
            let mut stmt = tx.prepare("PRAGMA table_info(secret_entries)")?;
            let cols = stmt
                .query_map([], |row| row.get::<_, String>(1))?
                .collect::<Result<Vec<_>, _>>()?;
            cols.iter().any(|c| c == "backend")
        };
        if !has_backend_col {
            tx.execute(
                "ALTER TABLE secret_entries ADD COLUMN backend TEXT NOT NULL DEFAULT 'os-keyring'",
                [],
            )?;
        }

        // Ensure `wait_for_port_ready` exists for Phase 1 databases upgrading to Phase 2
        let has_wait_port_col = {
            let mut stmt = tx.prepare("PRAGMA table_info(projects)")?;
            let cols = stmt
                .query_map([], |row| row.get::<_, String>(1))?
                .collect::<Result<Vec<_>, _>>()?;
            cols.iter().any(|c| c == "wait_for_port_ready")
        };
        if !has_wait_port_col {
            tx.execute(
                "ALTER TABLE projects ADD COLUMN wait_for_port_ready INTEGER NOT NULL DEFAULT 0",
                [],
            )?;
        }

        // Ensure `auto_build_before_start` exists for databases created earlier
        let has_auto_build_col = {
            let mut stmt = tx.prepare("PRAGMA table_info(services)")?;
            let cols = stmt
                .query_map([], |row| row.get::<_, String>(1))?
                .collect::<Result<Vec<_>, _>>()?;
            cols.iter().any(|c| c == "auto_build_before_start")
        };
        if !has_auto_build_col {
            tx.execute(
                "ALTER TABLE services ADD COLUMN auto_build_before_start INTEGER NOT NULL DEFAULT 0",
                [],
            )?;
        }

        // Seed default preferences once
        let defaults = [
            ("theme", "dark"),
            ("close_to_tray", "true"),
            ("log_buffer_lines", "3000"),
            ("java_default_utf8", "true"),
        ];
        for (k, v) in defaults {
            tx.execute(
                "INSERT OR IGNORE INTO settings (key, value) VALUES (?1, ?2)",
                params![k, v],
            )?;
        }
        tx.commit()?;
        Ok(())
    }

    // -------------------------------------------------------------------------
    // Settings & Activity
    // -------------------------------------------------------------------------

    pub fn get_setting(&self, key: &str, default: &str) -> String {
        let conn = self.lock_conn();
        conn.query_row(
            "SELECT value FROM settings WHERE key = ?1",
            params![key],
            |row| row.get::<_, String>(0),
        )
        .optional()
        .ok()
        .flatten()
        .unwrap_or_else(|| default.to_string())
    }

    pub fn set_setting(&self, key: &str, value: &str) -> AppResult<()> {
        let conn = self.lock_conn();
        conn.execute(
            "INSERT INTO settings (key, value) VALUES (?1, ?2)
             ON CONFLICT(key) DO UPDATE SET value = excluded.value",
            params![key, value],
        )?;
        Ok(())
    }

    pub fn get_log_buffer_lines(&self) -> usize {
        self.get_setting("log_buffer_lines", "3000")
            .parse::<usize>()
            .unwrap_or(3000)
            .clamp(200, 20000)
    }

    pub fn get_java_default_utf8(&self) -> bool {
        self.get_setting("java_default_utf8", "true") != "false"
    }

    /// Reads a font size in px, falling back when the stored value is missing or out of range.
    pub fn get_font_size(&self, key: &str, default: u32, range: RangeInclusive<u32>) -> u32 {
        self.get_setting(key, "")
            .parse::<u32>()
            .ok()
            .filter(|size| range.contains(size))
            .unwrap_or(default)
    }

    pub fn record_activity(&self, level: &str, category: &str, message: &str) {
        let conn = self.lock_conn();
        let _ = conn.execute(
            "INSERT INTO activity_logs (level, category, message, created_at) VALUES (?1, ?2, ?3, ?4)",
            params![level, category, message, utc_now_iso()],
        );
        let _ = conn.execute(
            "DELETE FROM activity_logs WHERE id <= (SELECT COALESCE(MAX(id), 0) - 500 FROM activity_logs)",
            [],
        );
    }

    pub fn clear_activity(&self) -> AppResult<()> {
        let conn = self.lock_conn();
        conn.execute("DELETE FROM activity_logs", [])?;
        Ok(())
    }

    pub fn list_activity(&self, limit: i64) -> AppResult<Vec<ActivityLog>> {
        let conn = self.lock_conn();
        let mut stmt = conn.prepare(
            "SELECT id, level, category, message, created_at
             FROM activity_logs ORDER BY id DESC LIMIT ?1",
        )?;
        let rows = stmt
            .query_map(params![limit.clamp(1, 200)], |r| {
                Ok(ActivityLog {
                    id: r.get(0)?,
                    level: r.get(1)?,
                    category: r.get(2)?,
                    message: r.get(3)?,
                    created_at: r.get(4)?,
                })
            })?
            .collect::<Result<Vec<_>, _>>()?;
        Ok(rows)
    }

    // -------------------------------------------------------------------------
    // Toolchains
    // -------------------------------------------------------------------------

    pub fn list_toolchains(&self, kind: Option<&str>) -> AppResult<Vec<Toolchain>> {
        let conn = self.lock_conn();
        if let Some(k) = kind {
            let valid = validate_toolchain_kind(k)?;
            let mut stmt = conn.prepare(
                "SELECT id, kind, name, version, home_path, is_default, created_at, updated_at
                 FROM toolchains WHERE kind = ?1
                 ORDER BY is_default DESC, name ASC",
            )?;
            let rows = stmt
                .query_map(params![valid], row_to_toolchain)?
                .collect::<Result<Vec<_>, _>>()?;
            Ok(rows)
        } else {
            let mut stmt = conn.prepare(
                "SELECT id, kind, name, version, home_path, is_default, created_at, updated_at
                 FROM toolchains
                 ORDER BY kind ASC, is_default DESC, name ASC",
            )?;
            let rows = stmt
                .query_map([], row_to_toolchain)?
                .collect::<Result<Vec<_>, _>>()?;
            Ok(rows)
        }
    }

    pub fn get_toolchain(&self, id: &str) -> AppResult<Option<Toolchain>> {
        let conn = self.lock_conn();
        let row = conn
            .query_row(
                "SELECT id, kind, name, version, home_path, is_default, created_at, updated_at
                 FROM toolchains WHERE id = ?1",
                params![id],
                row_to_toolchain,
            )
            .optional()?;
        Ok(row)
    }

    pub fn get_default_toolchain(&self, kind: &str) -> AppResult<Option<Toolchain>> {
        let valid = validate_toolchain_kind(kind)?;
        let conn = self.lock_conn();
        let row = conn
            .query_row(
                "SELECT id, kind, name, version, home_path, is_default, created_at, updated_at
                 FROM toolchains WHERE kind = ?1 AND is_default = 1 LIMIT 1",
                params![valid],
                row_to_toolchain,
            )
            .optional()?;
        Ok(row)
    }

    pub fn upsert_toolchain(&self, input: ToolchainUpsertIn) -> AppResult<Toolchain> {
        let kind = validate_toolchain_kind(&input.kind)?;
        let name = input.name.trim().to_string();
        if name.is_empty() {
            return Err(AppError::BadRequest(
                crate::i18n::tr("工具链名称不能为空", "Toolchain name cannot be empty").into(),
            ));
        }
        let home_path = input.home_path.trim().to_string();
        if home_path.is_empty() {
            return Err(AppError::BadRequest(
                crate::i18n::tr("工具链路径不能为空", "Toolchain path cannot be empty").into(),
            ));
        }
        let version = input.version.trim().to_string();
        let now = utc_now_iso();

        let mut conn = self.lock_conn();
        let tx = conn.transaction_with_behavior(TransactionBehavior::Immediate)?;

        // Check existing by id first, otherwise by (kind, home_path) case-insensitive on Windows
        let existing: Option<Toolchain> = if let Some(ref id) = normalize_opt_id(input.id.clone()) {
            tx.query_row(
                "SELECT id, kind, name, version, home_path, is_default, created_at, updated_at
                 FROM toolchains WHERE id = ?1",
                params![id],
                row_to_toolchain,
            )
            .optional()?
        } else {
            let mut stmt = tx.prepare(
                "SELECT id, kind, name, version, home_path, is_default, created_at, updated_at
                 FROM toolchains WHERE kind = ?1",
            )?;
            let candidates = stmt
                .query_map(params![&kind], row_to_toolchain)?
                .collect::<Result<Vec<_>, _>>()?;
            candidates.into_iter().find(|t| {
                #[cfg(windows)]
                {
                    t.home_path.eq_ignore_ascii_case(&home_path)
                }
                #[cfg(not(windows))]
                {
                    t.home_path == home_path
                }
            })
        };

        let has_any_default: bool = tx.query_row(
            "SELECT EXISTS(SELECT 1 FROM toolchains WHERE kind = ?1 AND is_default = 1)",
            params![&kind],
            |r| r.get::<_, i64>(0),
        )? != 0;

        let effective_default = match input.is_default {
            Some(flag) => flag,
            None => existing
                .as_ref()
                .map(|e| e.is_default)
                .unwrap_or(!has_any_default),
        };

        if effective_default {
            tx.execute(
                "UPDATE toolchains SET is_default = 0 WHERE kind = ?1",
                params![&kind],
            )?;
        }

        let saved = if let Some(mut prev) = existing {
            prev.kind = kind;
            prev.name = name;
            prev.version = version;
            prev.home_path = home_path;
            prev.is_default = effective_default;
            prev.updated_at = now;
            tx.execute(
                "UPDATE toolchains
                 SET kind = ?1, name = ?2, version = ?3, home_path = ?4, is_default = ?5, updated_at = ?6
                 WHERE id = ?7",
                params![
                    prev.kind,
                    prev.name,
                    prev.version,
                    prev.home_path,
                    if prev.is_default { 1 } else { 0 },
                    prev.updated_at,
                    prev.id
                ],
            )?;
            prev
        } else {
            let item = Toolchain {
                id: normalize_opt_id(input.id).unwrap_or_else(|| Uuid::new_v4().to_string()),
                kind,
                name,
                version,
                home_path,
                is_default: effective_default,
                created_at: now.clone(),
                updated_at: now,
            };
            tx.execute(
                "INSERT INTO toolchains (id, kind, name, version, home_path, is_default, created_at, updated_at)
                 VALUES (?1, ?2, ?3, ?4, ?5, ?6, ?7, ?8)",
                params![
                    item.id,
                    item.kind,
                    item.name,
                    item.version,
                    item.home_path,
                    if item.is_default { 1 } else { 0 },
                    item.created_at,
                    item.updated_at
                ],
            )?;
            item
        };

        tx.commit()?;
        Ok(saved)
    }

    pub fn set_default_toolchain(&self, id: &str) -> AppResult<Toolchain> {
        let mut conn = self.lock_conn();
        let tx = conn.transaction_with_behavior(TransactionBehavior::Immediate)?;
        let mut target = tx
            .query_row(
                "SELECT id, kind, name, version, home_path, is_default, created_at, updated_at
                 FROM toolchains WHERE id = ?1",
                params![id],
                row_to_toolchain,
            )
            .optional()?
            .ok_or_else(|| {
                AppError::NotFound(crate::tf!(
                    "未找到工具链：{id}",
                    "Toolchain not found: {id}"
                ))
            })?;

        let now = utc_now_iso();
        tx.execute(
            "UPDATE toolchains SET is_default = 0 WHERE kind = ?1",
            params![&target.kind],
        )?;
        tx.execute(
            "UPDATE toolchains SET is_default = 1, updated_at = ?1 WHERE id = ?2",
            params![&now, &target.id],
        )?;
        tx.commit()?;

        target.is_default = true;
        target.updated_at = now;
        Ok(target)
    }

    pub fn delete_toolchain(&self, id: &str) -> AppResult<()> {
        let conn = self.lock_conn();
        let affected = conn.execute("DELETE FROM toolchains WHERE id = ?1", params![id])?;
        if affected == 0 {
            return Err(AppError::NotFound(crate::tf!(
                "未找到工具链：{id}",
                "Toolchain not found: {id}"
            )));
        }
        Ok(())
    }

    // -------------------------------------------------------------------------
    // Projects
    // -------------------------------------------------------------------------

    pub fn list_projects(&self) -> AppResult<Vec<Project>> {
        let conn = self.lock_conn();
        let mut stmt = conn.prepare(
            "SELECT id, name, root_dir, default_jdk_id, default_maven_id, default_gradle_id,
                    wait_for_port_ready, notes, sort_order, created_at, updated_at
             FROM projects
             ORDER BY sort_order ASC, created_at ASC",
        )?;
        let rows = stmt
            .query_map([], row_to_project)?
            .collect::<Result<Vec<_>, _>>()?;
        Ok(rows)
    }

    pub fn get_project(&self, id: &str) -> AppResult<Option<Project>> {
        let conn = self.lock_conn();
        let row = conn
            .query_row(
                "SELECT id, name, root_dir, default_jdk_id, default_maven_id, default_gradle_id,
                        wait_for_port_ready, notes, sort_order, created_at, updated_at
                 FROM projects WHERE id = ?1",
                params![id],
                row_to_project,
            )
            .optional()?;
        Ok(row)
    }

    pub fn create_project(&self, input: ProjectCreateIn) -> AppResult<Project> {
        let name = input.name.trim().to_string();
        if name.is_empty() {
            return Err(AppError::BadRequest(
                crate::i18n::tr("项目组名称不能为空", "Project name cannot be empty").into(),
            ));
        }
        let now = utc_now_iso();
        let project = Project {
            id: Uuid::new_v4().to_string(),
            name,
            root_dir: input.root_dir.trim().to_string(),
            default_jdk_id: normalize_opt_id(input.default_jdk_id),
            default_maven_id: normalize_opt_id(input.default_maven_id),
            default_gradle_id: normalize_opt_id(input.default_gradle_id),
            wait_for_port_ready: input.wait_for_port_ready,
            notes: input.notes,
            sort_order: input.sort_order,
            created_at: now.clone(),
            updated_at: now,
        };
        let conn = self.lock_conn();
        conn.execute(
            "INSERT INTO projects (
                id, name, root_dir, default_jdk_id, default_maven_id, default_gradle_id,
                wait_for_port_ready, notes, sort_order, created_at, updated_at
             ) VALUES (?1, ?2, ?3, ?4, ?5, ?6, ?7, ?8, ?9, ?10, ?11)",
            params![
                project.id,
                project.name,
                project.root_dir,
                project.default_jdk_id,
                project.default_maven_id,
                project.default_gradle_id,
                if project.wait_for_port_ready { 1 } else { 0 },
                project.notes,
                project.sort_order,
                project.created_at,
                project.updated_at
            ],
        )?;
        Ok(project)
    }

    pub fn update_project(&self, id: &str, input: ProjectUpdateIn) -> AppResult<Project> {
        let conn = self.lock_conn();
        let mut existing = conn
            .query_row(
                "SELECT id, name, root_dir, default_jdk_id, default_maven_id, default_gradle_id,
                        wait_for_port_ready, notes, sort_order, created_at, updated_at
                 FROM projects WHERE id = ?1",
                params![id],
                row_to_project,
            )
            .optional()?
            .ok_or_else(|| {
                AppError::NotFound(crate::tf!("未找到项目组：{id}", "Project not found: {id}"))
            })?;

        if let Some(name) = input.name {
            let trimmed = name.trim().to_string();
            if trimmed.is_empty() {
                return Err(AppError::BadRequest(
                    crate::i18n::tr("项目组名称不能为空", "Project name cannot be empty").into(),
                ));
            }
            existing.name = trimmed;
        }
        if let Some(root_dir) = input.root_dir {
            existing.root_dir = root_dir.trim().to_string();
        }
        if let Some(jdk_id) = input.default_jdk_id {
            existing.default_jdk_id = normalize_opt_id(jdk_id);
        }
        if let Some(maven_id) = input.default_maven_id {
            existing.default_maven_id = normalize_opt_id(maven_id);
        }
        if let Some(gradle_id) = input.default_gradle_id {
            existing.default_gradle_id = normalize_opt_id(gradle_id);
        }
        if let Some(wait) = input.wait_for_port_ready {
            existing.wait_for_port_ready = wait;
        }
        if let Some(notes) = input.notes {
            existing.notes = notes;
        }
        if let Some(sort_order) = input.sort_order {
            existing.sort_order = sort_order;
        }
        existing.updated_at = utc_now_iso();

        conn.execute(
            "UPDATE projects
             SET name = ?1, root_dir = ?2, default_jdk_id = ?3, default_maven_id = ?4,
                 default_gradle_id = ?5, wait_for_port_ready = ?6, notes = ?7,
                 sort_order = ?8, updated_at = ?9
             WHERE id = ?10",
            params![
                existing.name,
                existing.root_dir,
                existing.default_jdk_id,
                existing.default_maven_id,
                existing.default_gradle_id,
                if existing.wait_for_port_ready { 1 } else { 0 },
                existing.notes,
                existing.sort_order,
                existing.updated_at,
                existing.id
            ],
        )?;
        Ok(existing)
    }

    pub fn delete_project(&self, id: &str) -> AppResult<()> {
        let mut conn = self.lock_conn();
        let tx = conn.transaction_with_behavior(TransactionBehavior::Immediate)?;
        let affected = tx.execute("DELETE FROM projects WHERE id = ?1", params![id])?;
        tx.execute(
            "DELETE FROM settings WHERE key=?1",
            params![crate::workflow::key(id)],
        )?;
        tx.commit()?;
        if affected == 0 {
            return Err(AppError::NotFound(crate::tf!(
                "未找到项目组：{id}",
                "Project not found: {id}"
            )));
        }
        Ok(())
    }

    // -------------------------------------------------------------------------
    // Services
    // -------------------------------------------------------------------------

    pub fn list_services(&self, project_id: Option<&str>) -> AppResult<Vec<Service>> {
        let conn = self.lock_conn();
        if let Some(pid) = project_id {
            let mut stmt = conn.prepare(
                "SELECT id, project_id, name, kind, root_dir, working_dir, module_name,
                        command, pre_command, jdk_id, jvm_args, spring_profile, env_json,
                        expected_port, auto_start_order, auto_build_before_start, sort_order,
                        created_at, updated_at
                 FROM services WHERE project_id = ?1
                 ORDER BY sort_order ASC, auto_start_order ASC, created_at ASC",
            )?;
            let rows = stmt
                .query_map(params![pid], row_to_service)?
                .collect::<Result<Vec<_>, _>>()?;
            Ok(rows)
        } else {
            let mut stmt = conn.prepare(
                "SELECT id, project_id, name, kind, root_dir, working_dir, module_name,
                        command, pre_command, jdk_id, jvm_args, spring_profile, env_json,
                        expected_port, auto_start_order, auto_build_before_start, sort_order,
                        created_at, updated_at
                 FROM services
                 ORDER BY project_id ASC, sort_order ASC, auto_start_order ASC, created_at ASC",
            )?;
            let rows = stmt
                .query_map([], row_to_service)?
                .collect::<Result<Vec<_>, _>>()?;
            Ok(rows)
        }
    }

    pub fn get_service(&self, id: &str) -> AppResult<Option<Service>> {
        let conn = self.lock_conn();
        let row = conn
            .query_row(
                "SELECT id, project_id, name, kind, root_dir, working_dir, module_name,
                        command, pre_command, jdk_id, jvm_args, spring_profile, env_json,
                        expected_port, auto_start_order, auto_build_before_start, sort_order,
                        created_at, updated_at
                 FROM services WHERE id = ?1",
                params![id],
                row_to_service,
            )
            .optional()?;
        Ok(row)
    }

    fn build_service_record(input: ServiceCreateIn) -> AppResult<Service> {
        let project_id = input.project_id.trim().to_string();
        if project_id.is_empty() {
            return Err(AppError::BadRequest(
                crate::i18n::tr("所属项目组不能为空", "Project ID cannot be empty").into(),
            ));
        }
        let name = input.name.trim().to_string();
        if name.is_empty() {
            return Err(AppError::BadRequest(
                crate::i18n::tr("服务名称不能为空", "Service name cannot be empty").into(),
            ));
        }
        let kind = validate_service_kind(&input.kind)?;
        let root_dir = input.root_dir.trim().to_string();
        if root_dir.is_empty() {
            return Err(AppError::BadRequest(
                crate::i18n::tr("工程根目录不能为空", "Root directory cannot be empty").into(),
            ));
        }
        let working_dir = {
            let w = input.working_dir.trim().to_string();
            if w.is_empty() {
                root_dir.clone()
            } else {
                w
            }
        };
        let command = input.command.trim().to_string();
        if command.is_empty() {
            return Err(AppError::BadRequest(
                crate::i18n::tr("启动命令不能为空", "Start command cannot be empty").into(),
            ));
        }
        let env_json = normalize_env_json(&input.env_json)?;
        let expected_port = validate_port(input.expected_port)?;
        let now = utc_now_iso();

        Ok(Service {
            id: Uuid::new_v4().to_string(),
            project_id,
            name,
            kind,
            root_dir,
            working_dir,
            module_name: input.module_name.trim().to_string(),
            command,
            pre_command: input.pre_command.trim().to_string(),
            jdk_id: normalize_opt_id(input.jdk_id),
            jvm_args: input.jvm_args.trim().to_string(),
            spring_profile: input.spring_profile.trim().to_string(),
            env_json,
            expected_port,
            auto_start_order: input.auto_start_order,
            auto_build_before_start: input.auto_build_before_start,
            sort_order: input.sort_order,
            created_at: now.clone(),
            updated_at: now,
        })
    }

    pub fn create_service(&self, input: ServiceCreateIn) -> AppResult<Service> {
        let svc = Self::build_service_record(input)?;
        let conn = self.lock_conn();
        conn.execute(
            "INSERT INTO services (
                id, project_id, name, kind, root_dir, working_dir, module_name,
                command, pre_command, jdk_id, jvm_args, spring_profile, env_json,
                expected_port, auto_start_order, auto_build_before_start, sort_order,
                created_at, updated_at
             ) VALUES (
                ?1, ?2, ?3, ?4, ?5, ?6, ?7,
                ?8, ?9, ?10, ?11, ?12, ?13,
                ?14, ?15, ?16, ?17, ?18, ?19
             )",
            params![
                svc.id,
                svc.project_id,
                svc.name,
                svc.kind,
                svc.root_dir,
                svc.working_dir,
                svc.module_name,
                svc.command,
                svc.pre_command,
                svc.jdk_id,
                svc.jvm_args,
                svc.spring_profile,
                svc.env_json,
                svc.expected_port.map(i64::from),
                svc.auto_start_order,
                if svc.auto_build_before_start { 1 } else { 0 },
                svc.sort_order,
                svc.created_at,
                svc.updated_at,
            ],
        )?;
        Ok(svc)
    }

    pub fn batch_create_services(&self, inputs: Vec<ServiceCreateIn>) -> AppResult<Vec<Service>> {
        if inputs.is_empty() {
            return Ok(Vec::new());
        }
        let mut records = Vec::with_capacity(inputs.len());
        for inp in inputs {
            records.push(Self::build_service_record(inp)?);
        }

        let mut conn = self.lock_conn();
        let tx = conn.transaction_with_behavior(TransactionBehavior::Immediate)?;
        for svc in &records {
            tx.execute(
                "INSERT INTO services (
                    id, project_id, name, kind, root_dir, working_dir, module_name,
                    command, pre_command, jdk_id, jvm_args, spring_profile, env_json,
                    expected_port, auto_start_order, auto_build_before_start, sort_order,
                    created_at, updated_at
                 ) VALUES (
                    ?1, ?2, ?3, ?4, ?5, ?6, ?7,
                    ?8, ?9, ?10, ?11, ?12, ?13,
                    ?14, ?15, ?16, ?17, ?18, ?19
                 )",
                params![
                    svc.id,
                    svc.project_id,
                    svc.name,
                    svc.kind,
                    svc.root_dir,
                    svc.working_dir,
                    svc.module_name,
                    svc.command,
                    svc.pre_command,
                    svc.jdk_id,
                    svc.jvm_args,
                    svc.spring_profile,
                    svc.env_json,
                    svc.expected_port.map(i64::from),
                    svc.auto_start_order,
                    if svc.auto_build_before_start { 1 } else { 0 },
                    svc.sort_order,
                    svc.created_at,
                    svc.updated_at,
                ],
            )?;
        }
        tx.commit()?;
        Ok(records)
    }

    /// Atomically inserts an imported project, its services, and its validated workflow JSON.
    pub fn import_project_bundle_tx(
        &self,
        project_input: ProjectCreateIn,
        service_inputs: Vec<ServiceCreateIn>,
        build_workflow: impl FnOnce(&str, &[Service]) -> AppResult<Option<String>>,
    ) -> AppResult<(Project, Vec<Service>)> {
        let name = project_input.name.trim().to_string();
        if name.is_empty() {
            return Err(AppError::BadRequest(
                crate::i18n::tr("项目组名称不能为空", "Project name cannot be empty").into(),
            ));
        }
        let now = utc_now_iso();
        let project = Project {
            id: Uuid::new_v4().to_string(),
            name,
            root_dir: project_input.root_dir.trim().to_string(),
            default_jdk_id: normalize_opt_id(project_input.default_jdk_id),
            default_maven_id: normalize_opt_id(project_input.default_maven_id),
            default_gradle_id: normalize_opt_id(project_input.default_gradle_id),
            wait_for_port_ready: project_input.wait_for_port_ready,
            notes: project_input.notes,
            sort_order: project_input.sort_order,
            created_at: now.clone(),
            updated_at: now,
        };

        let mut records = Vec::with_capacity(service_inputs.len());
        for mut inp in service_inputs {
            inp.project_id = project.id.clone();
            records.push(Self::build_service_record(inp)?);
        }

        let workflow_json = build_workflow(&project.id, &records)?;

        let mut conn = self.lock_conn();
        let tx = conn.transaction_with_behavior(TransactionBehavior::Immediate)?;
        tx.execute(
            "INSERT INTO projects (
                id, name, root_dir, default_jdk_id, default_maven_id, default_gradle_id,
                wait_for_port_ready, notes, sort_order, created_at, updated_at
             ) VALUES (?1, ?2, ?3, ?4, ?5, ?6, ?7, ?8, ?9, ?10, ?11)",
            params![
                project.id,
                project.name,
                project.root_dir,
                project.default_jdk_id,
                project.default_maven_id,
                project.default_gradle_id,
                if project.wait_for_port_ready { 1 } else { 0 },
                project.notes,
                project.sort_order,
                project.created_at,
                project.updated_at
            ],
        )?;
        for svc in &records {
            tx.execute(
                "INSERT INTO services (
                    id, project_id, name, kind, root_dir, working_dir, module_name,
                    command, pre_command, jdk_id, jvm_args, spring_profile, env_json,
                    expected_port, auto_start_order, auto_build_before_start, sort_order,
                    created_at, updated_at
                 ) VALUES (
                    ?1, ?2, ?3, ?4, ?5, ?6, ?7,
                    ?8, ?9, ?10, ?11, ?12, ?13,
                    ?14, ?15, ?16, ?17, ?18, ?19
                 )",
                params![
                    svc.id,
                    svc.project_id,
                    svc.name,
                    svc.kind,
                    svc.root_dir,
                    svc.working_dir,
                    svc.module_name,
                    svc.command,
                    svc.pre_command,
                    svc.jdk_id,
                    svc.jvm_args,
                    svc.spring_profile,
                    svc.env_json,
                    svc.expected_port.map(i64::from),
                    svc.auto_start_order,
                    if svc.auto_build_before_start { 1 } else { 0 },
                    svc.sort_order,
                    svc.created_at,
                    svc.updated_at,
                ],
            )?;
        }
        if let Some(wf) = workflow_json {
            let wf_key = crate::workflow::key(&project.id);
            tx.execute(
                "INSERT INTO settings (key, value) VALUES (?1, ?2)
                 ON CONFLICT(key) DO UPDATE SET value = excluded.value",
                params![wf_key, wf],
            )?;
        }
        tx.commit()?;
        Ok((project, records))
    }

    pub fn update_service(&self, id: &str, input: ServiceUpdateIn) -> AppResult<Service> {
        let conn = self.lock_conn();
        let mut existing = conn
            .query_row(
                "SELECT id, project_id, name, kind, root_dir, working_dir, module_name,
                        command, pre_command, jdk_id, jvm_args, spring_profile, env_json,
                        expected_port, auto_start_order, auto_build_before_start, sort_order,
                        created_at, updated_at
                 FROM services WHERE id = ?1",
                params![id],
                row_to_service,
            )
            .optional()?
            .ok_or_else(|| {
                AppError::NotFound(crate::tf!("未找到服务：{id}", "Service not found: {id}"))
            })?;

        if let Some(pid) = input.project_id {
            let trimmed = pid.trim().to_string();
            if trimmed.is_empty() {
                return Err(AppError::BadRequest(
                    crate::i18n::tr("所属项目组不能为空", "Project ID cannot be empty").into(),
                ));
            }
            existing.project_id = trimmed;
        }
        if let Some(name) = input.name {
            let trimmed = name.trim().to_string();
            if trimmed.is_empty() {
                return Err(AppError::BadRequest(
                    crate::i18n::tr("服务名称不能为空", "Service name cannot be empty").into(),
                ));
            }
            existing.name = trimmed;
        }
        if let Some(kind) = input.kind {
            existing.kind = validate_service_kind(&kind)?;
        }
        if let Some(root_dir) = input.root_dir {
            let trimmed = root_dir.trim().to_string();
            if trimmed.is_empty() {
                return Err(AppError::BadRequest(
                    crate::i18n::tr("工程根目录不能为空", "Root directory cannot be empty").into(),
                ));
            }
            existing.root_dir = trimmed;
        }
        if let Some(working_dir) = input.working_dir {
            let trimmed = working_dir.trim().to_string();
            existing.working_dir = if trimmed.is_empty() {
                existing.root_dir.clone()
            } else {
                trimmed
            };
        }
        if let Some(module_name) = input.module_name {
            existing.module_name = module_name.trim().to_string();
        }
        if let Some(command) = input.command {
            let trimmed = command.trim().to_string();
            if trimmed.is_empty() {
                return Err(AppError::BadRequest(
                    crate::i18n::tr("启动命令不能为空", "Start command cannot be empty").into(),
                ));
            }
            existing.command = trimmed;
        }
        if let Some(pre_command) = input.pre_command {
            existing.pre_command = pre_command.trim().to_string();
        }
        if let Some(jdk_id) = input.jdk_id {
            existing.jdk_id = normalize_opt_id(jdk_id);
        }
        if let Some(jvm_args) = input.jvm_args {
            existing.jvm_args = jvm_args.trim().to_string();
        }
        if let Some(spring_profile) = input.spring_profile {
            existing.spring_profile = spring_profile.trim().to_string();
        }
        if let Some(env_json) = input.env_json {
            existing.env_json = normalize_env_json(&env_json)?;
        }
        if let Some(port_opt) = input.expected_port {
            existing.expected_port = validate_port(port_opt)?;
        }
        if let Some(order) = input.auto_start_order {
            existing.auto_start_order = order;
        }
        if let Some(auto_build) = input.auto_build_before_start {
            existing.auto_build_before_start = auto_build;
        }
        if let Some(sort_order) = input.sort_order {
            existing.sort_order = sort_order;
        }
        existing.updated_at = utc_now_iso();

        conn.execute(
            "UPDATE services
             SET project_id = ?1, name = ?2, kind = ?3, root_dir = ?4, working_dir = ?5,
                 module_name = ?6, command = ?7, pre_command = ?8, jdk_id = ?9, jvm_args = ?10,
                 spring_profile = ?11, env_json = ?12, expected_port = ?13,
                 auto_start_order = ?14, auto_build_before_start = ?15, sort_order = ?16,
                 updated_at = ?17
             WHERE id = ?18",
            params![
                existing.project_id,
                existing.name,
                existing.kind,
                existing.root_dir,
                existing.working_dir,
                existing.module_name,
                existing.command,
                existing.pre_command,
                existing.jdk_id,
                existing.jvm_args,
                existing.spring_profile,
                existing.env_json,
                existing.expected_port.map(i64::from),
                existing.auto_start_order,
                if existing.auto_build_before_start {
                    1
                } else {
                    0
                },
                existing.sort_order,
                existing.updated_at,
                existing.id,
            ],
        )?;
        Ok(existing)
    }

    pub fn delete_service(&self, id: &str) -> AppResult<()> {
        let mut conn = self.lock_conn();
        let tx = conn.transaction_with_behavior(TransactionBehavior::Immediate)?;
        let project: Option<String> = tx
            .query_row(
                "SELECT project_id FROM services WHERE id=?1",
                params![id],
                |r| r.get(0),
            )
            .optional()?;
        if let Some(project) = project {
            let key = crate::workflow::key(&project);
            let raw: Option<String> = tx
                .query_row(
                    "SELECT value FROM settings WHERE key=?1",
                    params![key],
                    |r| r.get(0),
                )
                .optional()?;
            if let Some(raw) = raw {
                match serde_json::from_str::<crate::workflow::Workflow>(&raw) {
                    Ok(mut flow) => {
                        flow.remove_service(id);
                        tx.execute(
                            "UPDATE settings SET value=?1 WHERE key=?2",
                            params![serde_json::to_string(&flow)?, key],
                        )?;
                    }
                    Err(err) => {
                        tracing::warn!(
                            project_id = %project,
                            error = %err,
                            "corrupted workflow JSON encountered while deleting service; clearing key"
                        );
                        tx.execute("DELETE FROM settings WHERE key=?1", params![key])?;
                    }
                }
            }
        }
        let affected = tx.execute("DELETE FROM services WHERE id = ?1", params![id])?;
        tx.commit()?;
        if affected == 0 {
            return Err(AppError::NotFound(crate::tf!(
                "未找到服务：{id}",
                "Service not found: {id}"
            )));
        }
        Ok(())
    }

    pub fn update_service_orders(&self, orders: &[ServiceOrderItem]) -> AppResult<()> {
        if orders.is_empty() {
            return Ok(());
        }
        let now = utc_now_iso();
        let mut conn = self.lock_conn();
        let tx = conn.transaction_with_behavior(TransactionBehavior::Immediate)?;
        for item in orders {
            tx.execute(
                "UPDATE services SET auto_start_order = ?1, updated_at = ?2 WHERE id = ?3",
                params![item.auto_start_order, &now, &item.service_id],
            )?;
        }
        tx.commit()?;
        Ok(())
    }

    // -------------------------------------------------------------------------
    // Secrets metadata
    // -------------------------------------------------------------------------

    pub(crate) fn secret_backend(&self, key: &str) -> AppResult<Option<String>> {
        Ok(self
            .lock_conn()
            .query_row(
                "SELECT backend FROM secret_entries WHERE key = ?1",
                [key],
                |row| row.get(0),
            )
            .optional()?)
    }

    pub fn upsert_secret_meta(
        &self,
        key: &str,
        label: &str,
        backend: &str,
    ) -> AppResult<SecretEntryMeta> {
        let now = utc_now_iso();
        let conn = self.lock_conn();
        conn.execute(
            "INSERT INTO secret_entries (key, label, backend, updated_at) VALUES (?1, ?2, ?3, ?4)
             ON CONFLICT(key) DO UPDATE SET
                label = excluded.label,
                backend = excluded.backend,
                updated_at = excluded.updated_at",
            params![key, label, backend, now],
        )?;
        Ok(SecretEntryMeta {
            key: key.to_string(),
            label: label.to_string(),
            updated_at: now,
            backend: backend.to_string(),
        })
    }

    pub fn list_secret_metas(&self) -> AppResult<Vec<SecretEntryMeta>> {
        let conn = self.lock_conn();
        let mut stmt = conn.prepare(
            "SELECT key, label, updated_at, backend FROM secret_entries ORDER BY updated_at DESC",
        )?;
        let rows = stmt
            .query_map([], |r| {
                Ok(SecretEntryMeta {
                    key: r.get(0)?,
                    label: r.get(1)?,
                    updated_at: r.get(2)?,
                    backend: r.get(3)?,
                })
            })?
            .collect::<Result<Vec<_>, _>>()?;
        Ok(rows)
    }

    pub fn delete_secret_meta(&self, key: &str) -> AppResult<()> {
        let conn = self.lock_conn();
        conn.execute("DELETE FROM secret_entries WHERE key = ?1", params![key])?;
        Ok(())
    }

    #[cfg(test)]
    pub(crate) fn execute_batch_for_test(&self, sql: &str) {
        self.lock_conn()
            .execute_batch(sql)
            .expect("test SQL should succeed");
    }

    // -------------------------------------------------------------------------
    // Summary counts
    // -------------------------------------------------------------------------

    pub fn count_summary(&self) -> AppResult<(i64, i64, i64, i64, i64)> {
        let conn = self.lock_conn();
        let total_projects: i64 =
            conn.query_row("SELECT COUNT(*) FROM projects", [], |r| r.get(0))?;
        let total_services: i64 =
            conn.query_row("SELECT COUNT(*) FROM services", [], |r| r.get(0))?;
        let total_jdks: i64 = conn.query_row(
            "SELECT COUNT(*) FROM toolchains WHERE kind = 'jdk'",
            [],
            |r| r.get(0),
        )?;
        let total_toolchains: i64 =
            conn.query_row("SELECT COUNT(*) FROM toolchains", [], |r| r.get(0))?;
        let total_secrets: i64 =
            conn.query_row("SELECT COUNT(*) FROM secret_entries", [], |r| r.get(0))?;
        Ok((
            total_projects,
            total_services,
            total_jdks,
            total_toolchains,
            total_secrets,
        ))
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn crud_cascade_delete_and_foreign_key_set_null() {
        let db = Database::open_in_memory().unwrap();

        // 1. Toolchains CRUD & default toggle
        let jdk8 = db
            .upsert_toolchain(ToolchainUpsertIn {
                id: None,
                kind: "jdk".into(),
                name: "JDK 8".into(),
                version: "1.8.0_392".into(),
                home_path: r"C:\Java\jdk1.8.0_392".into(),
                is_default: Some(true),
            })
            .unwrap();
        assert!(jdk8.is_default);

        let jdk21 = db
            .upsert_toolchain(ToolchainUpsertIn {
                id: None,
                kind: "jdk".into(),
                name: "JDK 21".into(),
                version: "21.0.5".into(),
                home_path: r"C:\Java\jdk-21.0.5".into(),
                is_default: Some(false),
            })
            .unwrap();
        assert!(!jdk21.is_default);

        db.set_default_toolchain(&jdk21.id).unwrap();
        assert_eq!(
            db.get_default_toolchain("jdk").unwrap().unwrap().id,
            jdk21.id
        );
        assert!(!db.get_toolchain(&jdk8.id).unwrap().unwrap().is_default);

        // 2. Project with default_jdk_id
        let project = db
            .create_project(ProjectCreateIn {
                name: "电商平台".into(),
                root_dir: r"E:\work\mall".into(),
                default_jdk_id: Some(jdk21.id.clone()),
                default_maven_id: None,
                default_gradle_id: None,
                wait_for_port_ready: true,
                notes: "多模块微服务".into(),
                sort_order: 0,
            })
            .unwrap();
        assert_eq!(project.default_jdk_id.as_deref(), Some(jdk21.id.as_str()));
        assert!(project.wait_for_port_ready);

        // 3. Services with service-level JDK override
        let services = db
            .batch_create_services(vec![
                ServiceCreateIn {
                    project_id: project.id.clone(),
                    name: "legacy-order".into(),
                    kind: "java_maven".into(),
                    root_dir: r"E:\work\mall".into(),
                    working_dir: r"E:\work\mall".into(),
                    module_name: "legacy-order".into(),
                    command: "mvnw.cmd -pl legacy-order spring-boot:run".into(),
                    pre_command: "mvnw.cmd -pl legacy-order -am install -DskipTests".into(),
                    jdk_id: Some(jdk8.id.clone()),
                    jvm_args: "-Xmx512m".into(),
                    spring_profile: "dev".into(),
                    env_json: r#"{"SERVER_PORT":"8081"}"#.into(),
                    expected_port: Some(8081),
                    auto_start_order: 1,
                    auto_build_before_start: true,
                    sort_order: 0,
                },
                ServiceCreateIn {
                    project_id: project.id.clone(),
                    name: "admin-web".into(),
                    kind: "node".into(),
                    root_dir: r"E:\work\mall\admin-web".into(),
                    working_dir: r"E:\work\mall\admin-web".into(),
                    module_name: String::new(),
                    command: "pnpm run dev".into(),
                    pre_command: String::new(),
                    jdk_id: None,
                    jvm_args: String::new(),
                    spring_profile: String::new(),
                    env_json: "{}".into(),
                    expected_port: Some(5173),
                    auto_start_order: 2,
                    auto_build_before_start: false,
                    sort_order: 1,
                },
            ])
            .unwrap();
        assert_eq!(services.len(), 2);
        assert_eq!(db.list_services(Some(&project.id)).unwrap().len(), 2);

        // 4. Delete jdk8 -> service.jdk_id becomes NULL via ON DELETE SET NULL
        db.delete_toolchain(&jdk8.id).unwrap();
        let reloaded_svc = db.get_service(&services[0].id).unwrap().unwrap();
        assert_eq!(reloaded_svc.jdk_id, None);

        // 5. Delete jdk21 -> project.default_jdk_id becomes NULL via ON DELETE SET NULL
        db.delete_toolchain(&jdk21.id).unwrap();
        let reloaded_proj = db.get_project(&project.id).unwrap().unwrap();
        assert_eq!(reloaded_proj.default_jdk_id, None);

        // 6. Delete project -> all child services deleted via ON DELETE CASCADE
        db.delete_project(&project.id).unwrap();
        assert!(db.list_services(None).unwrap().is_empty());
    }

    #[test]
    fn delete_service_recovers_from_corrupted_workflow_json() {
        let db = Database::open_in_memory().unwrap();
        let project = db
            .create_project(ProjectCreateIn {
                name: "CorruptFlow".into(),
                root_dir: ".".into(),
                default_jdk_id: None,
                default_maven_id: None,
                default_gradle_id: None,
                wait_for_port_ready: false,
                notes: String::new(),
                sort_order: 0,
            })
            .unwrap();
        let svc = db
            .create_service(ServiceCreateIn {
                project_id: project.id.clone(),
                name: "api".into(),
                kind: "custom".into(),
                root_dir: ".".into(),
                working_dir: ".".into(),
                module_name: String::new(),
                command: "echo ok".into(),
                pre_command: String::new(),
                jdk_id: None,
                jvm_args: String::new(),
                spring_profile: String::new(),
                env_json: "{}".into(),
                expected_port: None,
                auto_start_order: 0,
                auto_build_before_start: false,
                sort_order: 0,
            })
            .unwrap();

        db.set_setting(&crate::workflow::key(&project.id), "{broken json")
            .unwrap();
        db.delete_service(&svc.id)
            .expect("corrupted workflow JSON must not block service deletion");
        assert!(db.get_service(&svc.id).unwrap().is_none());
        assert_eq!(
            db.get_setting(&crate::workflow::key(&project.id), "{}"),
            "{}"
        );
    }

    #[test]
    fn open_quarantines_corrupt_database_and_sidecars_then_recovers() {
        let tmp = tempfile::tempdir().unwrap();

        // 1. Direct sidecar quarantine moves main db + -wal / -shm / -journal cleanly.
        let sidecar_db = tmp.path().join("sidecar.db");
        fs::write(&sidecar_db, b"corrupt main").unwrap();
        fs::write(append_path_suffix(&sidecar_db, "-wal"), b"corrupt wal").unwrap();
        fs::write(append_path_suffix(&sidecar_db, "-shm"), b"corrupt shm").unwrap();
        fs::write(
            append_path_suffix(&sidecar_db, "-journal"),
            b"corrupt journal",
        )
        .unwrap();
        let backup = quarantine_corrupt_db_files(&sidecar_db).unwrap();
        assert!(!sidecar_db.exists());
        assert!(backup.is_file());
        assert!(append_path_suffix(&backup, "-wal").is_file());
        assert!(append_path_suffix(&backup, "-shm").is_file());
        assert!(append_path_suffix(&backup, "-journal").is_file());

        // 2. Corrupted (non-SQLite) data.db is automatically quarantined and recreated on open.
        let db_path = tmp.path().join("data.db");
        fs::write(&db_path, b"this is definitely not a valid sqlite database").unwrap();

        let db = Database::open(&db_path).expect("corrupt DB should auto-quarantine and recover");

        // Fresh database is fully usable and migrated.
        let project = db
            .create_project(ProjectCreateIn {
                name: "Recovered".into(),
                root_dir: ".".into(),
                default_jdk_id: None,
                default_maven_id: None,
                default_gradle_id: None,
                wait_for_port_ready: false,
                notes: String::new(),
                sort_order: 0,
            })
            .unwrap();
        assert_eq!(project.name, "Recovered");

        // Original corrupt DB was quarantined to a `.corrupt-*` backup.
        let entries: Vec<String> = fs::read_dir(tmp.path())
            .unwrap()
            .flatten()
            .filter_map(|e| e.file_name().to_str().map(String::from))
            .collect();
        assert!(
            entries.iter().any(|n| n.starts_with("data.db.corrupt-")
                && !n.ends_with("-wal")
                && !n.ends_with("-shm")),
            "expected quarantined corrupt db backup in {entries:?}"
        );

        // Activity log records the recovery warning for user visibility.
        let logs = db.list_activity(10).unwrap();
        assert!(
            logs.iter()
                .any(|l| l.level == "warn" && l.message.contains("data.db.corrupt-")),
            "expected recovery warning in activity_logs: {logs:?}"
        );

        // 3. Corrupted B-tree inside a real SQLite file (triggers quick_check / DatabaseCorrupt)
        //    also quarantines and recovers cleanly.
        drop(db);
        let btree_path = tmp.path().join("btree.db");
        {
            let real_db = Database::open(&btree_path).unwrap();
            for i in 0..25 {
                real_db
                    .set_setting(&format!("k-{i}"), &"x".repeat(512))
                    .unwrap();
            }
            // Checkpoint WAL into main file before corrupting an interior page.
            let conn = real_db.lock_conn();
            let _ = conn.execute_batch("PRAGMA wal_checkpoint(TRUNCATE);");
        }
        let mut raw = fs::read(&btree_path).unwrap();
        assert!(raw.len() > 8192);
        // Zero out interior B-tree page 2 while preserving the valid SQLite header on page 1.
        for b in &mut raw[4096..8192] {
            *b = 0xFF;
        }
        fs::write(&btree_path, &raw).unwrap();

        let recovered = Database::open(&btree_path)
            .expect("SQLite B-tree corruption should auto-quarantine and recover");
        assert!(recovered
            .list_activity(10)
            .unwrap()
            .iter()
            .any(|l| l.level == "warn" && l.message.contains("btree.db.corrupt-")));
    }

    #[test]
    fn concurrent_immediate_transactions_across_connections_succeed_without_busy_error() {
        let tmp = tempfile::tempdir().unwrap();
        let db_path = tmp.path().join("concurrent.db");
        let seed_db = Database::open(&db_path).unwrap();
        let project = seed_db
            .create_project(ProjectCreateIn {
                name: "Concurrent".into(),
                root_dir: ".".into(),
                default_jdk_id: None,
                default_maven_id: None,
                default_gradle_id: None,
                wait_for_port_ready: false,
                notes: String::new(),
                sort_order: 0,
            })
            .unwrap();

        let mut handles = Vec::new();
        for worker in 0..4 {
            let path = db_path.clone();
            let project_id = project.id.clone();
            handles.push(std::thread::spawn(move || {
                let conn_db = Database::open(&path).unwrap();
                for i in 0..8 {
                    conn_db
                        .batch_create_services(vec![ServiceCreateIn {
                            project_id: project_id.clone(),
                            name: format!("svc-{worker}-{i}"),
                            kind: "custom".into(),
                            root_dir: ".".into(),
                            working_dir: ".".into(),
                            module_name: String::new(),
                            command: "echo ok".into(),
                            pre_command: String::new(),
                            jdk_id: None,
                            jvm_args: String::new(),
                            spring_profile: String::new(),
                            env_json: "{}".into(),
                            expected_port: None,
                            auto_start_order: 0,
                            auto_build_before_start: false,
                            sort_order: 0,
                        }])
                        .unwrap();
                }
            }));
        }
        for handle in handles {
            handle.join().unwrap();
        }
        assert_eq!(seed_db.list_services(Some(&project.id)).unwrap().len(), 32);
    }
}

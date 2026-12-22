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

mod bundle_import;
mod migrate;
mod projects;
mod secrets;
mod services;
mod settings;
#[cfg(test)]
mod tests;
mod toolchains;

pub fn utc_now_iso() -> String {
    Utc::now().to_rfc3339()
}

fn validate_toolchain_kind(raw: &str) -> AppResult<String> {
    let trimmed = raw.trim().to_ascii_lowercase();
    if TOOLCHAIN_KINDS.contains(&trimmed.as_str()) {
        Ok(trimmed)
    } else {
        Err(AppError::BadRequest(crate::tf!(
            "不支持的工具链类型：{raw}（仅允许 jdk / maven / gradle / node / python / go / adb）",
            "Unsupported toolchain kind: {raw} (allowed: jdk / maven / gradle / node / python / go / adb)"
        )))
    }
}

fn validate_service_kind(raw: &str) -> AppResult<String> {
    let trimmed = raw.trim().to_ascii_lowercase();
    if SERVICE_KINDS.contains(&trimmed.as_str()) {
        Ok(trimmed)
    } else {
        Err(AppError::BadRequest(crate::tf!(
            "不支持的服务类型：{raw}（仅允许 node / java_maven / java_gradle / java_jar / python / go / custom）",
            "Unsupported service kind: {raw} (allowed: node / java_maven / java_gradle / java_jar / python / go / custom)"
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

/// Column order expected by `row_to_project`.
const PROJECT_COLUMNS: &str = "id, name, root_dir, default_jdk_id, default_maven_id,
    default_gradle_id, wait_for_port_ready, notes, sort_order, created_at, updated_at,
    default_node_id, default_python_id, default_go_id";

/// Column order expected by `row_to_service`.
const SERVICE_COLUMNS: &str = "id, project_id, name, kind, root_dir, working_dir, module_name,
    command, pre_command, jdk_id, jvm_args, spring_profile, env_json, expected_port,
    auto_start_order, auto_build_before_start, sort_order, created_at, updated_at, runtime_id";

fn insert_project(conn: &Connection, project: &Project) -> AppResult<()> {
    conn.execute(
        &format!(
            "INSERT INTO projects ({PROJECT_COLUMNS})
             VALUES (?1, ?2, ?3, ?4, ?5, ?6, ?7, ?8, ?9, ?10, ?11, ?12, ?13, ?14)"
        ),
        params![
            project.id,
            project.name,
            project.root_dir,
            project.default_jdk_id,
            project.default_maven_id,
            project.default_gradle_id,
            i64::from(project.wait_for_port_ready),
            project.notes,
            project.sort_order,
            project.created_at,
            project.updated_at,
            project.default_node_id,
            project.default_python_id,
            project.default_go_id,
        ],
    )?;
    Ok(())
}

fn insert_service(conn: &Connection, svc: &Service) -> AppResult<()> {
    conn.execute(
        &format!(
            "INSERT INTO services ({SERVICE_COLUMNS})
             VALUES (?1, ?2, ?3, ?4, ?5, ?6, ?7, ?8, ?9, ?10,
                     ?11, ?12, ?13, ?14, ?15, ?16, ?17, ?18, ?19, ?20)"
        ),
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
            i64::from(svc.auto_build_before_start),
            svc.sort_order,
            svc.created_at,
            svc.updated_at,
            svc.runtime_id,
        ],
    )?;
    Ok(())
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
        default_node_id: r.get(11)?,
        default_python_id: r.get(12)?,
        default_go_id: r.get(13)?,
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
        runtime_id: r.get(19)?,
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

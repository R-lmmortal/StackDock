use std::fs;
use std::ops::RangeInclusive;
use std::path::PathBuf;
use std::sync::Arc;

use serde_json::json;
use tauri::{AppHandle, State};
use tauri_plugin_autostart::ManagerExt as AutostartManagerExt;
use tauri_plugin_opener::OpenerExt;

use crate::bundle::{self, BundleExportReport, BundleImportPreview, BundleImportResult};
use crate::error::{AppError, AppResult};
use crate::fonts;
use crate::i18n::{normalize_locale_setting, set_locale_setting, tr};
use crate::inspector;
use crate::models::{
    LogEntry, Overview, PortEntry, Project, ProjectCreateIn, ProjectUpdateIn, ScanResult,
    SecretEntryMeta, SecretSaveIn, Service, ServiceArchitecture, ServiceCreateIn,
    ServiceMonitorData, ServiceOrderItem, ServiceRuntimeSnapshot, ServiceUpdateIn, Settings,
    SettingsUpdateIn, SystemFont, Toolchain, ToolchainUpsertIn,
};
use crate::ports;
use crate::rescan::{self, ProjectRescanResult};
use crate::scanner;
use crate::state::AppState;
use crate::toolchain;

// =============================================================================
// Overview & Settings
// =============================================================================

#[tauri::command]
pub fn get_overview(state: State<'_, Arc<AppState>>) -> AppResult<Overview> {
    let (total_projects, total_services, total_jdks, total_toolchains, total_secrets) =
        state.db.count_summary()?;
    let (running_services, crashed_services) = state.processes.running_and_crashed_counts();
    let total_memory_mb = state.processes.total_memory_mb();
    let recent_logs = state.db.list_activity(40)?;
    Ok(Overview {
        total_projects,
        total_services,
        running_services,
        crashed_services,
        total_memory_mb,
        total_jdks,
        total_toolchains,
        total_secrets,
        app_version: env!("CARGO_PKG_VERSION").to_string(),
        data_dir: state.data_dir.to_string_lossy().to_string(),
        recent_logs,
    })
}

const UI_FONT_SIZES: RangeInclusive<u32> = 12..=16;
const LOG_FONT_SIZES: RangeInclusive<u32> = 10..=18;

/// Font names end up in a CSS `font-family` value, so characters that could end the quoted
/// name are refused instead of escaped; no real family name contains them.
fn validate_font_name(name: &str) -> AppResult<()> {
    let invalid = |c: char| c.is_control() || matches!(c, '"' | '\\' | ';' | '{' | '}');
    if name.chars().count() > 100 || name.chars().any(invalid) {
        return Err(AppError::BadRequest(
            tr("字体名称无效", "Invalid font name").into(),
        ));
    }
    Ok(())
}

fn validate_font_size(label: &str, size: u32, range: RangeInclusive<u32>) -> AppResult<()> {
    if !range.contains(&size) {
        return Err(AppError::BadRequest(crate::tf!(
            "{label}需在 {} 到 {} 之间",
            "{label} must be between {} and {}",
            range.start(),
            range.end()
        )));
    }
    Ok(())
}

fn read_settings_snapshot(state: &AppState, os_auto_start: Option<bool>) -> Settings {
    let raw_locale = state.db.get_setting("locale", "auto");
    let locale = normalize_locale_setting(&raw_locale)
        .unwrap_or("auto")
        .to_string();
    Settings {
        health: state.processes.health_config(),
        notifications: state.db.get_setting("notifications", "false") == "true",
        theme: state.db.get_setting("theme", "dark"),
        locale,
        close_to_tray: state.db.get_setting("close_to_tray", "true") != "false",
        auto_start: os_auto_start
            .unwrap_or_else(|| state.db.get_setting("auto_start", "false") == "true"),
        start_minimized: state.db.get_setting("start_minimized", "true") != "false",
        log_buffer_lines: state.db.get_log_buffer_lines(),
        java_default_utf8: state.db.get_java_default_utf8(),
        ui_font: state.db.get_setting("ui_font", ""),
        code_font: state.db.get_setting("code_font", ""),
        ui_font_size: state.db.get_font_size("ui_font_size", 13, UI_FONT_SIZES),
        log_font_size: state.db.get_font_size("log_font_size", 12, LOG_FONT_SIZES),
        data_dir: state.data_dir.to_string_lossy().to_string(),
        app_version: env!("CARGO_PKG_VERSION").to_string(),
    }
}

#[tauri::command]
pub fn get_settings(app: AppHandle, state: State<'_, Arc<AppState>>) -> AppResult<Settings> {
    let os_auto_start = app.autolaunch().is_enabled().ok();
    Ok(read_settings_snapshot(&state, os_auto_start))
}

#[tauri::command]
pub async fn update_settings(
    app: AppHandle,
    state: State<'_, Arc<AppState>>,
    input: SettingsUpdateIn,
) -> AppResult<Settings> {
    if let Some(ref theme) = input.theme {
        if theme != "dark" && theme != "light" {
            return Err(AppError::BadRequest(
                tr(
                    "外观主题仅支持 dark 或 light",
                    "Theme must be either dark or light",
                )
                .into(),
            ));
        }
    }
    let validated_locale = match input.locale.as_deref() {
        Some(raw) => Some(normalize_locale_setting(raw).ok_or_else(|| {
            AppError::BadRequest(
                tr(
                    "界面语言仅支持 auto、zh-CN 或 en",
                    "Language must be auto, zh-CN, or en",
                )
                .into(),
            )
        })?),
        None => None,
    };
    if let Some(lines) = input.log_buffer_lines {
        if !(200..=20000).contains(&lines) {
            return Err(AppError::BadRequest(
                tr(
                    "日志缓冲行数需在 200 到 20,000 之间",
                    "Log buffer lines must be between 200 and 20,000",
                )
                .into(),
            ));
        }
    }

    for name in [&input.ui_font, &input.code_font].into_iter().flatten() {
        validate_font_name(name)?;
    }
    if let Some(size) = input.ui_font_size {
        validate_font_size(tr("界面字号", "UI font size"), size, UI_FONT_SIZES)?;
    }
    if let Some(size) = input.log_font_size {
        validate_font_size(tr("日志字号", "Log font size"), size, LOG_FONT_SIZES)?;
    }

    if input.health.is_some_and(|cfg| !cfg.valid()) {
        return Err(AppError::BadRequest(
            tr("健康检查参数无效", "Invalid health check settings").into(),
        ));
    }
    if let Some(theme) = input.theme {
        state.db.set_setting("theme", &theme)?;
        crate::tray::sync_window_theme(&app, &theme);
    }
    if let Some(locale) = validated_locale {
        state.db.set_setting("locale", locale)?;
        set_locale_setting(locale);
        crate::tray::refresh_menu(&app, &state);
        crate::tray::refresh_tray_tooltip(&app, &state);
    }
    if let Some(close_to_tray) = input.close_to_tray {
        state.db.set_setting(
            "close_to_tray",
            if close_to_tray { "true" } else { "false" },
        )?;
    }
    if let Some(auto_start) = input.auto_start {
        let autolaunch = app.autolaunch();
        if auto_start {
            autolaunch.enable().map_err(|e| {
                AppError::Internal(crate::tf!(
                    "开启开机自启失败：{e}",
                    "Failed to enable autostart: {e}"
                ))
            })?;
        } else if autolaunch.is_enabled().unwrap_or(false) {
            autolaunch.disable().map_err(|e| {
                AppError::Internal(crate::tf!(
                    "关闭开机自启失败：{e}",
                    "Failed to disable autostart: {e}"
                ))
            })?;
        }
        state
            .db
            .set_setting("auto_start", if auto_start { "true" } else { "false" })?;
    }
    if let Some(start_minimized) = input.start_minimized {
        state.db.set_setting(
            "start_minimized",
            if start_minimized { "true" } else { "false" },
        )?;
    }
    if let Some(lines) = input.log_buffer_lines {
        state
            .db
            .set_setting("log_buffer_lines", &lines.to_string())?;
        state.processes.set_buffer_lines(lines);
    }
    if let Some(java_utf8) = input.java_default_utf8 {
        state.db.set_setting(
            "java_default_utf8",
            if java_utf8 { "true" } else { "false" },
        )?;
    }
    if let Some(font) = input.ui_font {
        state.db.set_setting("ui_font", font.trim())?;
    }
    if let Some(font) = input.code_font {
        state.db.set_setting("code_font", font.trim())?;
    }
    if let Some(size) = input.ui_font_size {
        state.db.set_setting("ui_font_size", &size.to_string())?;
    }
    if let Some(size) = input.log_font_size {
        state.db.set_setting("log_font_size", &size.to_string())?;
    }

    if let Some(enabled) = input.notifications {
        state
            .db
            .set_setting("notifications", if enabled { "true" } else { "false" })?;
    }
    if let Some(config) = input.health {
        state
            .db
            .set_setting("health", &serde_json::to_string(&config)?)?;
        state.processes.configure_health(config);
    }
    state.emit("state-changed", json!({ "kind": "settings" }));
    let os_auto_start = app.autolaunch().is_enabled().ok();
    Ok(read_settings_snapshot(&state, os_auto_start))
}

#[tauri::command]
pub async fn list_system_fonts() -> AppResult<Vec<SystemFont>> {
    Ok(fonts::list_system_fonts())
}

#[tauri::command]
pub fn clear_activity_logs(state: State<'_, Arc<AppState>>) -> AppResult<()> {
    state.db.clear_activity()?;
    state.emit("state-changed", json!({ "kind": "activity" }));
    Ok(())
}

#[tauri::command]
pub fn open_data_dir(app: AppHandle, state: State<'_, Arc<AppState>>) -> AppResult<()> {
    fs::create_dir_all(&state.data_dir).map_err(|e| {
        AppError::Internal(crate::tf!(
            "创建数据目录失败：{e}",
            "Failed to create data directory: {e}"
        ))
    })?;
    app.opener()
        .open_path(state.data_dir.to_string_lossy().as_ref(), None::<&str>)
        .map_err(|e| {
            AppError::Internal(crate::tf!(
                "打开数据目录失败：{e}",
                "Failed to open data directory: {e}"
            ))
        })?;
    Ok(())
}

#[tauri::command]
pub fn open_path_in_explorer(app: AppHandle, path: String) -> AppResult<()> {
    let trimmed = path.trim();
    if trimmed.is_empty() {
        return Err(AppError::BadRequest(
            tr("目录路径不能为空", "Directory path cannot be empty").into(),
        ));
    }
    let p = PathBuf::from(trimmed);
    if !p.exists() {
        return Err(AppError::NotFound(crate::tf!(
            "路径不存在：{trimmed}",
            "Path does not exist: {trimmed}"
        )));
    }
    app.opener().open_path(trimmed, None::<&str>).map_err(|e| {
        AppError::Internal(crate::tf!(
            "打开目录失败：{e}",
            "Failed to open directory: {e}"
        ))
    })?;
    Ok(())
}

// =============================================================================
// Projects
// =============================================================================

#[tauri::command]
pub fn list_projects(state: State<'_, Arc<AppState>>) -> AppResult<Vec<Project>> {
    state.db.list_projects()
}

#[tauri::command]
pub fn create_project(
    state: State<'_, Arc<AppState>>,
    input: ProjectCreateIn,
) -> AppResult<Project> {
    let proj = state.db.create_project(input)?;
    state.db.record_activity(
        "info",
        "project",
        &crate::tf!("新建项目组：{}", "Created project: {}", proj.name),
    );
    state.emit("state-changed", json!({ "kind": "projects" }));
    Ok(proj)
}

#[tauri::command]
pub fn update_project(
    app: AppHandle,
    state: State<'_, Arc<AppState>>,
    id: String,
    input: ProjectUpdateIn,
) -> AppResult<Project> {
    let proj = state.db.update_project(&id, input)?;
    crate::tray::refresh_menu(&app, &state);
    state.db.record_activity(
        "info",
        "project",
        &crate::tf!("更新项目组：{}", "Updated project: {}", proj.name),
    );
    state.emit("state-changed", json!({ "kind": "projects" }));
    Ok(proj)
}

#[tauri::command]
pub async fn delete_project(
    app: AppHandle,
    state: State<'_, Arc<AppState>>,
    id: String,
) -> AppResult<()> {
    let proj_name = state
        .db
        .get_project(&id)?
        .map(|p| p.name)
        .unwrap_or_else(|| id.clone());
    // Stop all running services in this project before cascade deleting
    let ids = state
        .db
        .list_services(Some(&id))?
        .into_iter()
        .map(|s| s.id)
        .collect::<Vec<_>>();
    state.processes.stop_project(&state.db, &id).await?;
    state.db.delete_project(&id)?;
    crate::tray::refresh_menu(&app, &state);
    state.processes.forget_services(&ids);
    state.db.record_activity(
        "warn",
        "project",
        &crate::tf!("删除项目组：{proj_name}", "Deleted project: {proj_name}"),
    );
    state.emit("state-changed", json!({ "kind": "projects" }));
    Ok(())
}

// =============================================================================
// Services & Directory Scanner
// =============================================================================

#[tauri::command]
pub async fn scan_directory(path: String) -> AppResult<ScanResult> {
    let pb = PathBuf::from(path.trim());
    tokio::task::spawn_blocking(move || scanner::scan_directory(&pb))
        .await
        .map_err(|e| AppError::Internal(crate::tf!("扫描任务异常：{e}", "Scan task failed: {e}")))?
}

#[tauri::command]
pub async fn rescan_project(
    state: State<'_, Arc<AppState>>,
    project_id: String,
    override_dir: Option<String>,
) -> AppResult<ProjectRescanResult> {
    let shared = state.inner().clone();
    tokio::task::spawn_blocking(move || {
        rescan::rescan_project(
            &shared.db,
            &shared.processes,
            &project_id,
            override_dir.as_deref(),
        )
    })
    .await
    .map_err(|e| AppError::Internal(crate::tf!("扫描任务异常：{e}", "Scan task failed: {e}")))?
}

#[tauri::command]
pub async fn export_project_bundle(
    state: State<'_, Arc<AppState>>,
    project_id: String,
    target_path: String,
    redact_sensitive: Option<bool>,
) -> AppResult<BundleExportReport> {
    let clean_path = target_path.trim().to_string();
    if clean_path.is_empty() {
        return Err(AppError::BadRequest(
            tr("导出文件路径不能为空", "Export file path cannot be empty").into(),
        ));
    }
    let shared = state.inner().clone();
    let pid = project_id.clone();
    let redact = redact_sensitive.unwrap_or(true);
    let path_buf = PathBuf::from(&clean_path);
    let report = tokio::task::spawn_blocking(move || {
        bundle::export_project_bundle(&shared.db, &pid, &path_buf, redact)
    })
    .await
    .map_err(|e| {
        AppError::Internal(crate::tf!(
            "导出配置包任务异常：{e}",
            "Bundle export task failed: {e}"
        ))
    })??;
    let proj_name = state
        .db
        .get_project(&project_id)?
        .map(|p| p.name)
        .unwrap_or(project_id);
    state.db.record_activity(
        "info",
        "project",
        &crate::tf!(
            "已导出项目「{proj_name}」配置包（{} 个服务）至 {clean_path}",
            "Exported bundle for \"{proj_name}\" ({} service(s)) to {clean_path}",
            report.service_count
        ),
    );
    Ok(report)
}

#[tauri::command]
pub async fn preview_project_bundle(
    state: State<'_, Arc<AppState>>,
    source_path: String,
) -> AppResult<BundleImportPreview> {
    let clean_path = source_path.trim().to_string();
    if clean_path.is_empty() {
        return Err(AppError::BadRequest(
            tr("配置包文件路径不能为空", "Bundle file path cannot be empty").into(),
        ));
    }
    let shared = state.inner().clone();
    let path_buf = PathBuf::from(&clean_path);
    tokio::task::spawn_blocking(move || {
        bundle::preview_project_bundle(&shared.db, shared.secrets.as_ref(), &path_buf)
    })
    .await
    .map_err(|e| {
        AppError::Internal(crate::tf!(
            "解析配置包任务异常：{e}",
            "Bundle preview task failed: {e}"
        ))
    })?
}

#[tauri::command]
pub async fn import_project_bundle(
    app: AppHandle,
    state: State<'_, Arc<AppState>>,
    source_path: String,
    target_root_dir: String,
    project_name_override: Option<String>,
) -> AppResult<BundleImportResult> {
    let clean_src = source_path.trim().to_string();
    let clean_root = target_root_dir.trim().to_string();
    if clean_src.is_empty() || clean_root.is_empty() {
        return Err(AppError::BadRequest(
            tr(
                "请同时选择配置包文件和目标项目根目录",
                "Please choose both a bundle file and a target project root directory",
            )
            .into(),
        ));
    }
    let shared = state.inner().clone();
    let src_buf = PathBuf::from(&clean_src);
    let root_buf = PathBuf::from(&clean_root);
    let result = tokio::task::spawn_blocking(move || {
        bundle::import_project_bundle(
            &shared.db,
            shared.secrets.as_ref(),
            &src_buf,
            &root_buf,
            project_name_override.as_deref(),
        )
    })
    .await
    .map_err(|e| {
        AppError::Internal(crate::tf!(
            "导入配置包任务异常：{e}",
            "Bundle import task failed: {e}"
        ))
    })??;

    crate::tray::refresh_menu(&app, &state);
    state.db.record_activity(
        "info",
        "project",
        &crate::tf!(
            "已从配置包导入项目「{}」（{} 个服务）",
            "Imported project \"{}\" ({} service(s)) from bundle",
            result.project.name,
            result.services.len()
        ),
    );
    state.emit("state-changed", json!({ "kind": "projects" }));
    Ok(result)
}

#[tauri::command]
pub fn list_services(
    state: State<'_, Arc<AppState>>,
    project_id: Option<String>,
) -> AppResult<Vec<Service>> {
    state.db.list_services(project_id.as_deref())
}

#[tauri::command]
pub fn create_service(
    state: State<'_, Arc<AppState>>,
    input: ServiceCreateIn,
) -> AppResult<Service> {
    let svc = state.db.create_service(input)?;
    state.db.record_activity(
        "info",
        "service",
        &crate::tf!("新增服务：{}", "Created service: {}", svc.name),
    );
    state.emit("state-changed", json!({ "kind": "services" }));
    Ok(svc)
}

#[tauri::command]
pub fn batch_create_services(
    state: State<'_, Arc<AppState>>,
    inputs: Vec<ServiceCreateIn>,
) -> AppResult<Vec<Service>> {
    let count = inputs.len();
    let created = state.db.batch_create_services(inputs)?;
    state.db.record_activity(
        "info",
        "service",
        &crate::tf!(
            "批量导入 {count} 个服务",
            "Batch imported {count} service(s)"
        ),
    );
    state.emit("state-changed", json!({ "kind": "services" }));
    Ok(created)
}

#[tauri::command]
pub fn update_service(
    state: State<'_, Arc<AppState>>,
    id: String,
    input: ServiceUpdateIn,
) -> AppResult<Service> {
    let svc = state.db.update_service(&id, input)?;
    state.db.record_activity(
        "info",
        "service",
        &crate::tf!("更新服务配置：{}", "Updated service config: {}", svc.name),
    );
    state.emit("state-changed", json!({ "kind": "services" }));
    Ok(svc)
}

#[tauri::command]
pub async fn delete_service(
    app: AppHandle,
    state: State<'_, Arc<AppState>>,
    id: String,
) -> AppResult<()> {
    let svc_name = state
        .db
        .get_service(&id)?
        .map(|s| s.name)
        .unwrap_or_else(|| id.clone());
    state.processes.stop_service(&state.db, &id).await?;
    state.db.delete_service(&id)?;
    crate::tray::refresh_menu(&app, &state);
    state.processes.forget_services(std::slice::from_ref(&id));
    state.db.record_activity(
        "warn",
        "service",
        &crate::tf!("删除服务：{svc_name}", "Deleted service: {svc_name}"),
    );
    state.emit("state-changed", json!({ "kind": "services" }));
    Ok(())
}

#[tauri::command]
pub fn update_service_orders(
    state: State<'_, Arc<AppState>>,
    orders: Vec<ServiceOrderItem>,
) -> AppResult<()> {
    state.db.update_service_orders(&orders)?;
    state.emit("state-changed", json!({ "kind": "services" }));
    Ok(())
}

// =============================================================================
// Process Control & Logs
// =============================================================================

#[tauri::command]
pub async fn start_service(
    state: State<'_, Arc<AppState>>,
    id: String,
) -> AppResult<ServiceRuntimeSnapshot> {
    state
        .processes
        .start_service(&state.db, &state.secrets, &id)
        .await
}

#[tauri::command]
pub async fn stop_service(
    state: State<'_, Arc<AppState>>,
    id: String,
) -> AppResult<ServiceRuntimeSnapshot> {
    state.processes.stop_service(&state.db, &id).await
}

#[tauri::command]
pub async fn restart_service(
    state: State<'_, Arc<AppState>>,
    id: String,
) -> AppResult<ServiceRuntimeSnapshot> {
    state
        .processes
        .restart_service(&state.db, &state.secrets, &id)
        .await
}

#[tauri::command]
pub async fn run_service_prebuild(
    state: State<'_, Arc<AppState>>,
    id: String,
) -> AppResult<ServiceRuntimeSnapshot> {
    state
        .processes
        .run_service_prebuild(&state.db, &state.secrets, &id)
        .await
}

#[tauri::command]
pub async fn run_service_build_action(
    state: State<'_, Arc<AppState>>,
    id: String,
    action: String,
) -> AppResult<ServiceRuntimeSnapshot> {
    state
        .processes
        .run_service_build_action(&state.db, &state.secrets, &id, &action)
        .await
}

#[tauri::command]
pub async fn start_project(
    state: State<'_, Arc<AppState>>,
    project_id: String,
    wait_for_ready: Option<bool>,
) -> AppResult<Vec<ServiceRuntimeSnapshot>> {
    let project = state
        .db
        .get_project(&project_id)?
        .ok_or_else(|| AppError::NotFound(tr("项目已删除", "Project was deleted").into()))?;
    let flow = crate::workflow::Workflow::load(&state.db, &project_id)?;
    let _ = flow.tiers(state.db.list_services(Some(&project_id))?, None)?;
    let should_wait =
        flow.wait_between_tiers(wait_for_ready.unwrap_or(project.wait_for_port_ready));

    if should_wait {
        // Run sequential wait-for-port-ready orchestration in background so the UI stays responsive
        let pm = state.processes.clone();
        let db = state.db.clone();
        let secrets = state.secrets.clone();
        let pid = project_id.clone();
        let gen = pm.bump_project_batch_gen(&pid);
        tauri::async_runtime::spawn(async move {
            let batch = crate::process::Batch {
                db: &db,
                secrets: &secrets,
                project: &pid,
                subset: None,
                wait: wait_for_ready,
                emit_failure: true,
            };
            let _ = pm.start_reserved(batch, gen).await;
        });
        return Ok(state.processes.get_snapshots());
    }

    state
        .processes
        .start_project(&state.db, &state.secrets, &project_id, Some(false))
        .await
}

#[tauri::command]
pub async fn stop_project(
    state: State<'_, Arc<AppState>>,
    project_id: String,
) -> AppResult<Vec<ServiceRuntimeSnapshot>> {
    state.processes.stop_project(&state.db, &project_id).await
}

#[tauri::command]
pub async fn stop_all_services(state: State<'_, Arc<AppState>>) -> AppResult<()> {
    state.processes.stop_all(&state.db).await?;
    state.db.record_activity(
        "warn",
        "service",
        tr("已停止全部托管服务", "Stopped all managed services"),
    );
    state.emit("state-changed", json!({ "kind": "process_stopped_all" }));
    Ok(())
}

#[tauri::command]
pub fn get_launch_progress(state: State<'_, Arc<AppState>>) -> Vec<crate::process::LaunchProgress> {
    state.processes.launch_progress()
}

#[tauri::command]
pub fn get_runtime_snapshots(
    state: State<'_, Arc<AppState>>,
) -> AppResult<Vec<ServiceRuntimeSnapshot>> {
    Ok(state.processes.get_snapshots())
}

#[tauri::command]
pub fn get_service_logs(
    state: State<'_, Arc<AppState>>,
    service_id: String,
    limit: Option<usize>,
) -> AppResult<Vec<LogEntry>> {
    Ok(state.processes.get_logs(&service_id, limit))
}

#[tauri::command]
pub fn clear_service_logs(state: State<'_, Arc<AppState>>, service_id: String) -> u64 {
    state.processes.clear_logs(&service_id)
}

#[tauri::command]
pub async fn watch_logs(
    state: State<'_, Arc<AppState>>,
    cursors: std::collections::HashMap<String, u64>,
) -> AppResult<()> {
    if !cursors.is_empty() {
        state.processes.ensure_flusher_running();
        state.processes.pause_logs(false);
    }
    state.processes.watch_logs(cursors);
    Ok(())
}

#[tauri::command]
pub async fn export_service_logs(
    state: State<'_, Arc<AppState>>,
    service_id: String,
    target_path: String,
    strip_ansi: Option<bool>,
) -> AppResult<usize> {
    let clean_path = target_path.trim().to_string();
    if clean_path.is_empty() {
        return Err(AppError::BadRequest(
            tr("导出文件路径不能为空", "Export file path cannot be empty").into(),
        ));
    }
    let pm = state.processes.clone();
    let sid = service_id.clone();
    let path_buf = PathBuf::from(&clean_path);
    let strip = strip_ansi.unwrap_or(true);
    let count = tokio::task::spawn_blocking(move || pm.export_service_logs(&sid, &path_buf, strip))
        .await
        .map_err(|e| {
            AppError::Internal(crate::tf!(
                "导出日志任务异常：{e}",
                "Log export task failed: {e}"
            ))
        })??;

    let svc_name = state
        .db
        .get_service(&service_id)?
        .map(|s| s.name)
        .unwrap_or(service_id);
    state.db.record_activity(
        "info",
        "logs",
        &crate::tf!(
            "已导出服务「{svc_name}」日志（{count} 行）至 {clean_path}",
            "Exported logs for \"{svc_name}\" ({count} lines) to {clean_path}"
        ),
    );
    state.emit("state-changed", json!({ "kind": "logs_exported" }));
    Ok(count)
}

// =============================================================================
// Service Architecture Inspector & Live Monitor
// =============================================================================

#[tauri::command]
pub async fn inspect_service_architecture(
    state: State<'_, Arc<AppState>>,
    service_id: String,
) -> AppResult<ServiceArchitecture> {
    let service = state.db.get_service(&service_id)?.ok_or_else(|| {
        AppError::NotFound(crate::tf!(
            "服务不存在：{service_id}",
            "Service not found: {service_id}"
        ))
    })?;
    let project = state.db.get_project(&service.project_id)?;
    let siblings = state.db.list_services(Some(&service.project_id))?;
    let started_at = state.processes.active_started_at(&service_id);

    tokio::task::spawn_blocking(move || {
        inspector::inspect_service_architecture(&service, project.as_ref(), &siblings, started_at)
    })
    .await
    .map_err(|e| {
        AppError::Internal(crate::tf!(
            "分析服务架构异常：{e}",
            "Failed to inspect service architecture: {e}"
        ))
    })?
}

#[tauri::command]
pub async fn get_service_monitor(
    state: State<'_, Arc<AppState>>,
    service_id: String,
) -> AppResult<ServiceMonitorData> {
    let all_services = state.db.list_services(None)?;
    let service = all_services.iter().find(|s| s.id == service_id).cloned();
    let pm = state.processes.clone();
    tokio::task::spawn_blocking(move || {
        pm.get_service_monitor(&service_id, service.as_ref(), &all_services)
    })
    .await
    .map_err(|e| {
        AppError::Internal(crate::tf!(
            "获取服务监控数据异常：{e}",
            "Failed to fetch service monitor data: {e}"
        ))
    })
}

// =============================================================================
// Port Radar
// =============================================================================

#[tauri::command]
pub async fn scan_listening_ports(state: State<'_, Arc<AppState>>) -> AppResult<Vec<PortEntry>> {
    let services = state.db.list_services(None)?;
    let pm = state.processes.clone();
    tokio::task::spawn_blocking(move || {
        let managed_pids = pm.all_managed_pids();
        ports::scan_listening_ports(&services, &managed_pids)
    })
    .await
    .map_err(|e| {
        AppError::Internal(crate::tf!(
            "端口扫描任务异常：{e}",
            "Port scan task failed: {e}"
        ))
    })?
}

#[tauri::command]
pub async fn kill_port_process(state: State<'_, Arc<AppState>>, pid: u32) -> AppResult<()> {
    let pm = state.processes.clone();
    let managed_service_id =
        tokio::task::spawn_blocking(move || pm.all_managed_pids().get(&pid).cloned())
            .await
            .map_err(|e| {
                AppError::Internal(crate::tf!(
                    "进程归属检查异常：{e}",
                    "Failed to check process ownership: {e}"
                ))
            })?;

    if let Some(sid) = managed_service_id {
        state.processes.stop_service(&state.db, &sid).await?;
        state.db.record_activity(
            "warn",
            "ports",
            &crate::tf!(
                "通过端口雷达停止托管服务进程 (PID {pid})",
                "Stopped managed service process via Port Radar (PID {pid})"
            ),
        );
        return Ok(());
    }

    tokio::task::spawn_blocking(move || ports::kill_unmanaged_pid(pid))
        .await
        .map_err(|e| {
            AppError::Internal(crate::tf!(
                "终止进程任务异常：{e}",
                "Failed to kill process: {e}"
            ))
        })??;

    state.db.record_activity(
        "warn",
        "ports",
        &crate::tf!(
            "通过端口雷达强制结束占用进程 PID {pid}",
            "Terminated process PID {pid} via Port Radar"
        ),
    );
    state.emit("state-changed", json!({ "kind": "port_killed" }));
    Ok(())
}

// =============================================================================
// Toolchains
// =============================================================================

#[tauri::command]
pub fn list_toolchains(
    state: State<'_, Arc<AppState>>,
    kind: Option<String>,
) -> AppResult<Vec<Toolchain>> {
    state.db.list_toolchains(kind.as_deref())
}

#[tauri::command]
pub async fn detect_toolchains(state: State<'_, Arc<AppState>>) -> AppResult<Vec<Toolchain>> {
    let discovered = tokio::task::spawn_blocking(toolchain::detect_local_toolchains)
        .await
        .map_err(|e| {
            AppError::Internal(crate::tf!(
                "探测本机工具链失败：{e}",
                "Failed to detect local toolchains: {e}"
            ))
        })?;

    let mut saved_count = 0usize;
    for item in discovered {
        if item.version.is_empty() {
            state.db.record_activity(
                "warn",
                "toolchain",
                &crate::tf!(
                    "未能确认版本，已跳过 {}",
                    "Skipped {} (could not verify version)",
                    item.home_path
                ),
            );
            continue;
        }
        let home_path = item.home_path.clone();
        match state.db.upsert_toolchain(item) {
            Ok(_) => saved_count += 1,
            Err(err) => {
                tracing::warn!(
                    home_path = %home_path,
                    error = %err,
                    "failed to save detected toolchain"
                );
            }
        }
    }

    state.db.record_activity(
        "info",
        "toolchain",
        &crate::tf!(
            "自动探测完成，已同步 {saved_count} 个本机工具链",
            "Auto-detect finished, synced {saved_count} local toolchain(s)"
        ),
    );
    state.emit("state-changed", json!({ "kind": "toolchains" }));
    state.db.list_toolchains(None)
}

#[tauri::command]
pub async fn upsert_toolchain(
    state: State<'_, Arc<AppState>>,
    mut input: ToolchainUpsertIn,
) -> AppResult<Toolchain> {
    // Auto-probe version if empty and path exists on disk
    let kind_c = input.kind.clone();
    let path_c = PathBuf::from(input.home_path.trim());
    if input.version.trim().is_empty() && path_c.exists() {
        if let Ok(Some(probed)) =
            tokio::task::spawn_blocking(move || toolchain::probe_toolchain_path(&kind_c, &path_c))
                .await
        {
            input.version = probed.version;
            input.home_path = probed.home_path;
            if input.name.trim().is_empty() {
                input.name = probed.name;
            }
        }
    }

    let tc = state.db.upsert_toolchain(input)?;
    state.db.record_activity(
        "info",
        "toolchain",
        &crate::tf!(
            "已保存工具链：{} ({})",
            "Saved toolchain: {} ({})",
            tc.name,
            tc.kind
        ),
    );
    state.emit("state-changed", json!({ "kind": "toolchains" }));
    Ok(tc)
}

#[tauri::command]
pub fn set_default_toolchain(state: State<'_, Arc<AppState>>, id: String) -> AppResult<Toolchain> {
    let tc = state.db.set_default_toolchain(&id)?;
    state.db.record_activity(
        "info",
        "toolchain",
        &crate::tf!(
            "已设 {} 为全局默认 {}",
            "Set {} as global default {}",
            tc.name,
            tc.kind.to_uppercase()
        ),
    );
    state.emit("state-changed", json!({ "kind": "toolchains" }));
    Ok(tc)
}

#[tauri::command]
pub fn delete_toolchain(state: State<'_, Arc<AppState>>, id: String) -> AppResult<()> {
    let name = state
        .db
        .get_toolchain(&id)?
        .map(|t| t.name)
        .unwrap_or_else(|| id.clone());
    state.db.delete_toolchain(&id)?;
    state.db.record_activity(
        "warn",
        "toolchain",
        &crate::tf!("移除工具链：{name}", "Removed toolchain: {name}"),
    );
    state.emit("state-changed", json!({ "kind": "toolchains" }));
    Ok(())
}

// =============================================================================
// Secrets Vault (OS Keyring + AES-256-GCM Fallback)
// =============================================================================

#[tauri::command]
pub fn list_secrets(state: State<'_, Arc<AppState>>) -> AppResult<Vec<SecretEntryMeta>> {
    state.db.list_secret_metas()
}

#[tauri::command]
pub fn save_secret(
    state: State<'_, Arc<AppState>>,
    input: SecretSaveIn,
) -> AppResult<SecretEntryMeta> {
    let key = input.key.trim().to_string();
    if key.is_empty() {
        return Err(AppError::BadRequest(
            tr("密钥键名不能为空", "Secret key cannot be empty").into(),
        ));
    }
    if input.value.is_empty() {
        return Err(AppError::BadRequest(
            tr("密钥内容不能为空", "Secret value cannot be empty").into(),
        ));
    }
    let label = if input.label.trim().is_empty() {
        key.clone()
    } else {
        input.label.trim().to_string()
    };
    let meta = persist_secret(
        &state.db,
        state.secrets.as_ref(),
        &key,
        &label,
        &input.value,
    )?;
    state.db.record_activity(
        "info",
        "vault",
        &crate::tf!(
            "已写入凭据（{}）：{key}",
            "Saved secret ({}): {key}",
            meta.backend
        ),
    );
    state.emit("state-changed", json!({ "kind": "secrets" }));
    Ok(meta)
}

/// Writes the secret first, then SQLite metadata. If metadata persistence fails,
/// restore the previous vault value or delete only a newly created entry.
pub(crate) fn persist_secret(
    db: &crate::db::Database,
    secrets: &dyn crate::secrets::SecretStore,
    key: &str,
    label: &str,
    value: &str,
) -> AppResult<SecretEntryMeta> {
    let prior_backend = db.secret_backend(key)?;
    let (backend, previous) = secrets.replace(key, value, prior_backend.as_deref())?;
    match db.upsert_secret_meta(key, label, backend) {
        Ok(meta) => {
            secrets.finish_write(key, backend);
            Ok(meta)
        }
        Err(err) => {
            if let Err(rollback) = secrets.restore(key, backend, previous.as_deref()) {
                return Err(AppError::Internal(crate::tf!(
                    "保存凭据元数据失败（{err}），回滚凭据也失败（{rollback}），请核对凭据",
                    "Secret metadata write failed ({err}) and rollback failed ({rollback}). Verify the stored credential."
                )));
            }
            Err(err)
        }
    }
}

#[tauri::command]
pub fn reveal_secret(state: State<'_, Arc<AppState>>, key: String) -> AppResult<String> {
    state.secrets.try_get(key.trim())?.ok_or_else(|| {
        AppError::NotFound(crate::tf!(
            "凭据库中不存在：{key}",
            "Secret not found in vault: {key}"
        ))
    })
}

#[tauri::command]
pub fn delete_secret(state: State<'_, Arc<AppState>>, key: String) -> AppResult<()> {
    let k = key.trim();
    state.secrets.delete(k)?;
    state.db.delete_secret_meta(k)?;
    state.db.record_activity(
        "warn",
        "vault",
        &crate::tf!("已移除凭据：{k}", "Removed secret: {k}"),
    );
    state.emit("state-changed", json!({ "kind": "secrets" }));
    Ok(())
}

#[cfg(test)]
mod tests {
    use super::{persist_secret, validate_font_name, validate_font_size, UI_FONT_SIZES};
    use crate::db::Database;
    use crate::secrets::{InMemorySecretStore, SecretStore};

    #[test]
    fn font_settings_reject_css_breakouts_and_out_of_range_sizes() {
        for ok in ["", "Microsoft YaHei UI", "微软雅黑", "Arial (Custom) 2.0"] {
            assert!(validate_font_name(ok).is_ok(), "{ok}");
        }
        for bad in ["a\"; color: red", "a\\", "a;b", "a{b}", "a\nb"] {
            assert!(validate_font_name(bad).is_err(), "{bad}");
        }
        assert!(validate_font_size("界面字号", 14, UI_FONT_SIZES).is_ok());
        assert!(validate_font_size("界面字号", 11, UI_FONT_SIZES).is_err());
        assert!(validate_font_size("界面字号", 17, UI_FONT_SIZES).is_err());
    }

    #[test]
    fn persist_secret_aborts_when_previous_value_is_unreadable() {
        struct Unreadable(InMemorySecretStore);
        impl SecretStore for Unreadable {
            fn try_get(&self, _: &str) -> crate::error::AppResult<Option<String>> {
                Err(crate::error::AppError::Internal("read failed".into()))
            }
            fn set(&self, key: &str, value: &str) -> crate::error::AppResult<&'static str> {
                self.0.set(key, value)
            }
            fn delete(&self, key: &str) -> crate::error::AppResult<()> {
                self.0.delete(key)
            }
        }
        let db = Database::open_in_memory().unwrap();
        let secrets = Unreadable(InMemorySecretStore::new());
        persist_secret(&db, &secrets.0, "api_key", "API", "old").unwrap();
        db.execute_batch_for_test(
            "CREATE TRIGGER fail_update BEFORE UPDATE ON secret_entries
            BEGIN SELECT RAISE(ABORT, 'simulated failure'); END;",
        );
        let result = persist_secret(&db, &secrets, "api_key", "Changed", "new");
        assert!(result.unwrap_err().to_string().contains("read failed"));
        assert_eq!(secrets.0.get("api_key").as_deref(), Some("old"));
        assert_eq!(db.list_secret_metas().unwrap()[0].label, "API");
    }

    #[test]
    fn persist_secret_reports_both_metadata_and_rollback_failures() {
        struct CannotUndo;
        impl SecretStore for CannotUndo {
            fn try_get(&self, _: &str) -> crate::error::AppResult<Option<String>> {
                Ok(None)
            }
            fn set(&self, _: &str, _: &str) -> crate::error::AppResult<&'static str> {
                Ok(crate::secrets::BACKEND_MEMORY)
            }
            fn delete(&self, _: &str) -> crate::error::AppResult<()> {
                Err(crate::error::AppError::Internal("undo failed".into()))
            }
        }
        let db = Database::open_in_memory().unwrap();
        db.execute_batch_for_test(
            "CREATE TRIGGER fail_save BEFORE INSERT ON secret_entries
            BEGIN SELECT RAISE(ABORT, 'metadata failed'); END;",
        );
        let error = persist_secret(&db, &CannotUndo, "key", "label", "test-value")
            .unwrap_err()
            .to_string();
        assert!(error.contains("metadata failed") && error.contains("undo failed"));
        assert!(!error.contains("test-value"));
    }

    #[test]
    fn file_vault_restores_updates_and_rejects_unreadable_data() {
        use crate::secrets::{KeyringSecretStore, BACKEND_ENCRYPTED_FILE};
        let dir = tempfile::tempdir().unwrap();
        let db = Database::open_in_memory().unwrap();
        let store = KeyringSecretStore::new_file_fallback_only(dir.path().into());
        let meta = persist_secret(&db, &store, "api", "API", "old").unwrap();
        assert_eq!(meta.backend, BACKEND_ENCRYPTED_FILE);
        db.execute_batch_for_test(
            "CREATE TRIGGER fail_save BEFORE INSERT ON secret_entries
            BEGIN SELECT RAISE(ABORT, 'metadata failed'); END;",
        );
        for key in ["api", "new_key"] {
            let error = persist_secret(&db, &store, key, "Changed", "new").unwrap_err();
            assert!(error.to_string().contains("metadata failed"));
        }
        assert_eq!(store.try_get("api").unwrap().as_deref(), Some("old"));
        assert!(store.try_get("new_key").unwrap().is_none());
        db.execute_batch_for_test("DROP TRIGGER fail_save;");
        let vault = dir.path().join("vault.enc");
        std::fs::write(&vault, b"truncated").unwrap();
        assert!(store.try_get("api").is_err());
        assert!(persist_secret(&db, &store, "api", "Changed", "new").is_err());
        assert_eq!(std::fs::read(vault).unwrap(), b"truncated");
        assert_eq!(db.list_secret_metas().unwrap()[0].label, "API");
    }

    #[test]
    fn persist_secret_rolls_back_vault_when_metadata_write_fails() {
        let db = Database::open_in_memory().unwrap();
        let secrets = InMemorySecretStore::new();

        persist_secret(&db, &secrets, "api_key", "API", "first-value").unwrap();
        assert_eq!(secrets.get("api_key").as_deref(), Some("first-value"));
        assert_eq!(db.list_secret_metas().unwrap().len(), 1);

        db.execute_batch_for_test(
            "CREATE TRIGGER fail_save BEFORE INSERT ON secret_entries
            BEGIN SELECT RAISE(ABORT, 'simulated failure'); END;",
        );

        let create_err = persist_secret(&db, &secrets, "new_key", "New", "created-value");
        assert!(create_err.is_err());
        assert_eq!(
            secrets.get("new_key"),
            None,
            "a newly written secret must be removed when metadata persistence fails"
        );
        assert_eq!(
            secrets.get("api_key").as_deref(),
            Some("first-value"),
            "rollback of a new key must not delete a different existing secret"
        );

        let update_err = persist_secret(&db, &secrets, "api_key", "API", "second-value");
        assert!(update_err.is_err());
        assert_eq!(
            secrets.get("api_key").as_deref(),
            Some("first-value"),
            "updating an existing secret must restore the previous vault value"
        );
    }
}

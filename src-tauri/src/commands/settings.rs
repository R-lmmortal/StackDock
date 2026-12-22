//! Overview, settings, fonts and opening folders.

use super::*;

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

pub(super) const UI_FONT_SIZES: RangeInclusive<u32> = 12..=16;
const LOG_FONT_SIZES: RangeInclusive<u32> = 10..=18;

/// Font names end up in a CSS `font-family` value, so characters that could end the quoted
/// name are refused instead of escaped; no real family name contains them.
pub(super) fn validate_font_name(name: &str) -> AppResult<()> {
    let invalid = |c: char| c.is_control() || matches!(c, '"' | '\\' | ';' | '{' | '}');
    if name.chars().count() > 100 || name.chars().any(invalid) {
        return Err(AppError::BadRequest(
            tr("字体名称无效", "Invalid font name").into(),
        ));
    }
    Ok(())
}

pub(super) fn validate_font_size(
    label: &str,
    size: u32,
    range: RangeInclusive<u32>,
) -> AppResult<()> {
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
        native_console: state.db.get_setting("native_console", "false") == "true",
        log_theme: state.db.get_setting("log_theme", "dark"),
        log_timestamps: state.db.get_setting("log_timestamps", "true") != "false",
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
        #[cfg(target_os = "macos")]
        mcp_executable: std::env::current_exe()
            .ok()
            .map(|p| p.to_string_lossy().into_owned()),
        #[cfg(not(target_os = "macos"))]
        mcp_executable: None,
        #[cfg(target_os = "macos")]
        mcp_enabled: state.mcp.enabled(),
        #[cfg(not(target_os = "macos"))]
        mcp_enabled: false,
        mcp_control: state.db.get_setting("mcp_control", "false") == "true",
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
    if let Some(ref theme) = input.log_theme {
        if !matches!(theme.as_str(), "light" | "dark" | "auto") {
            return Err(AppError::BadRequest(
                tr("无效的日志主题", "Invalid log theme").into(),
            ));
        }
    }
    if let Some(ref theme) = input.theme {
        if !matches!(theme.as_str(), "dark" | "light" | "auto") {
            return Err(AppError::BadRequest(
                tr(
                    "外观主题仅支持 dark、light 或 auto",
                    "Theme must be dark, light, or auto",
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
    if let Some(theme) = input.log_theme {
        state.db.set_setting("log_theme", &theme)?;
    }
    if let Some(enabled) = input.native_console {
        state
            .db
            .set_setting("native_console", if enabled { "true" } else { "false" })?;
        state.processes.set_native_console(enabled);
    }
    if let Some(enabled) = input.log_timestamps {
        state
            .db
            .set_setting("log_timestamps", if enabled { "true" } else { "false" })?;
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
    #[cfg(target_os = "macos")]
    {
        if let Some(enabled) = input.mcp_enabled {
            state.mcp.configure(state.inner(), enabled)?;
        }
        if let Some(control) = input.mcp_control {
            let allow = state.mcp.enabled() && control;
            state
                .db
                .set_setting("mcp_control", if allow { "true" } else { "false" })?;
        }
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

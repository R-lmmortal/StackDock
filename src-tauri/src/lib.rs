pub mod bundle;
pub mod commands;
mod config_guard;
#[cfg(windows)]
pub mod console_ctrl;
pub mod db;
pub mod error;
pub mod fonts;
pub mod git;
pub mod i18n;
pub mod inspector;
#[cfg(target_os = "macos")]
pub mod mcp;
// The tools do not depend on the platform, so their tests run everywhere.
#[cfg(all(test, not(target_os = "macos")))]
#[path = "mcp/tools.rs"]
mod mcp_tools;
pub mod models;
mod notifications;
pub mod ports;
pub mod process;
pub mod rescan;
pub mod scanner;
pub mod secrets;
pub mod state;
pub mod toolchain;
pub mod tray;
mod updates;
pub mod workflow;
mod workflow_commands;

use std::collections::HashMap;
use std::sync::atomic::{AtomicBool, Ordering};
use std::sync::{Arc, Mutex};

use tauri::{AppHandle, Emitter, Manager, RunEvent, Window, WindowEvent};
use tauri_plugin_autostart::MacosLauncher;
use tracing_subscriber::EnvFilter;

use crate::state::{default_data_dir, AppState};

pub(crate) const AUTOSTART_ARG: &str = "--autostart";
pub(crate) const MINIMIZED_ARG: &str = "--minimized";

static QUITTING: AtomicBool = AtomicBool::new(false);
static SAVED_MAIN_BOUNDS: Mutex<Option<SavedWindowBounds>> = Mutex::new(None);

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub(crate) struct SavedWindowBounds {
    pub x: i32,
    pub y: i32,
    pub width: u32,
    pub height: u32,
    pub maximized: bool,
}

impl SavedWindowBounds {
    pub(crate) fn from_raw(
        x: i32,
        y: i32,
        width: u32,
        height: u32,
        maximized: bool,
    ) -> Option<Self> {
        // Ignore degenerate or Windows minimized (-32000, -32000) coordinates.
        if width < 400 || height < 300 || x <= -10_000 || y <= -10_000 {
            return None;
        }
        Some(Self {
            x,
            y,
            width,
            height,
            maximized,
        })
    }
}

pub(crate) fn is_quitting() -> bool {
    QUITTING.load(Ordering::Acquire)
}

pub(crate) fn should_keep_running_in_tray(
    exit_code: Option<i32>,
    quitting: bool,
    close_to_tray: bool,
) -> bool {
    exit_code.is_none() && !quitting && close_to_tray
}

pub(crate) fn should_start_silently<I, S>(args: I, start_minimized: bool) -> bool
where
    I: IntoIterator<Item = S>,
    S: AsRef<str>,
{
    let mut has_autostart = false;
    let mut has_minimized = false;
    for arg in args {
        match arg.as_ref() {
            AUTOSTART_ARG => has_autostart = true,
            MINIMIZED_ARG => has_minimized = true,
            _ => {}
        }
    }
    has_minimized || (has_autostart && start_minimized)
}

pub(crate) fn should_reveal_on_second_instance<I, S>(args: I, start_minimized: bool) -> bool
where
    I: IntoIterator<Item = S>,
    S: AsRef<str>,
{
    !should_start_silently(args.into_iter().skip(1), start_minimized)
}

pub(crate) fn saved_main_bounds() -> Option<SavedWindowBounds> {
    *SAVED_MAIN_BOUNDS.lock().unwrap_or_else(|p| p.into_inner())
}

fn save_main_window_bounds(window: &Window) {
    if window.label() != "main" || window.is_minimized().unwrap_or(false) {
        return;
    }
    let maximized = window.is_maximized().unwrap_or(false);
    let mut guard = SAVED_MAIN_BOUNDS.lock().unwrap_or_else(|p| p.into_inner());
    if maximized {
        if let Some(prev) = guard.as_mut() {
            prev.maximized = true;
        } else if let (Ok(pos), Ok(size)) = (window.outer_position(), window.inner_size()) {
            *guard = SavedWindowBounds::from_raw(pos.x, pos.y, size.width, size.height, true);
        }
        return;
    }
    if let (Ok(pos), Ok(size)) = (window.outer_position(), window.inner_size()) {
        if let Some(bounds) =
            SavedWindowBounds::from_raw(pos.x, pos.y, size.width, size.height, false)
        {
            *guard = Some(bounds);
        }
    }
}

/// Quits the application after giving every service the chance to shut down cleanly.
/// The window disappears at once; the process stays until the services are gone (a few seconds at most).
pub(crate) fn quit_gracefully(app: &AppHandle, state: &Arc<AppState>) {
    if QUITTING.swap(true, Ordering::AcqRel) {
        return;
    }
    for window in app.webview_windows().values() {
        let _ = window.hide();
    }
    let app = app.clone();
    let state = Arc::clone(state);
    tauri::async_runtime::spawn(async move {
        let _ = state.processes.stop_all(&state.db).await;
        // `RunEvent::Exit` kills whatever is still left.
        app.exit(0);
    });
}

#[cfg_attr(mobile, tauri::mobile_entry_point)]
pub fn run() {
    #[cfg(target_os = "macos")]
    toolchain::hydrate_macos_login_path();

    let _ = tracing_subscriber::fmt()
        .with_env_filter(
            EnvFilter::from_default_env().add_directive(
                format!("{}=info", env!("CARGO_CRATE_NAME"))
                    .parse()
                    .unwrap(),
            ),
        )
        .try_init();

    let app = tauri::Builder::default()
        // Register single-instance FIRST so duplicate launches immediately wake the running tray
        // instance and exit before touching SQLite or creating another WebView2 process.
        .plugin(tauri_plugin_single_instance::init(|app, args, _cwd| {
            let start_minimized = app
                .try_state::<Arc<AppState>>()
                .map(|st| st.db.get_setting("start_minimized", "true") != "false")
                .unwrap_or(true);
            if should_reveal_on_second_instance(&args, start_minimized) {
                tray::reveal_main_window(app);
            }
        }))
        .plugin(tauri_plugin_autostart::init(
            MacosLauncher::LaunchAgent,
            Some(vec![AUTOSTART_ARG]),
        ))
        .plugin(tauri_plugin_opener::init())
        .plugin(tauri_plugin_dialog::init())
        .plugin(tauri_plugin_notification::init())
        .setup(move |app| {
            let data_dir = default_data_dir();
            let st =
                AppState::open_default(data_dir).expect("failed to initialize StackDock state");
            i18n::set_locale_setting(&st.db.get_setting("locale", "auto"));
            app.manage(st.clone());

            let handle = app.handle().clone();

            {
                let h = handle.clone();
                let st_emit = st.clone();
                st.set_emitter(Box::new(move |event, payload| {
                    if event == "state-changed" || event == "service-status" {
                        tray::refresh_tray_tooltip(&h, &st_emit);
                    }
                    notifications::handle(&h, &st_emit, event, &payload);
                    if !h.webview_windows().is_empty() {
                        let _ = h.emit(event, payload);
                    }
                }));
            }

            tauri::async_runtime::spawn(st.processes.clone().monitor_health());
            #[cfg(target_os = "macos")]
            if st.db.get_setting("mcp_enabled", "false") == "true" {
                if let Err(err) = st.mcp.configure(&st, true) {
                    st.db.record_activity("error", "MCP", &err.to_string());
                }
            }
            config_guard::install(&handle);
            #[cfg(target_os = "macos")]
            tray::refresh_macos_app_menu(&handle);
            tray::setup_tray(&handle, st.clone())?;

            let start_minimized = st.db.get_setting("start_minimized", "true") != "false";
            if should_start_silently(std::env::args().skip(1), start_minimized) {
                // Silent boot: skip creating the WebView2 window so StackDock starts directly in
                // the system tray at ~5 MiB until clicked or woken by a second launch.
                st.processes.pause_logs(true);
            } else {
                tray::create_main_window(&handle, false)?;
            }

            // Phase 2: Lightweight RSS memory monitor — polls every 3s ONLY when main window is visible
            // and at least one managed service is actively running.
            let mon_handle = handle.clone();
            let mon_state = st.clone();
            tauri::async_runtime::spawn(async move {
                let mut interval = tokio::time::interval(std::time::Duration::from_secs(3));
                interval.set_missed_tick_behavior(tokio::time::MissedTickBehavior::Skip);
                loop {
                    interval.tick().await;
                    let visible = mon_handle
                        .get_webview_window("main")
                        .map(|w| {
                            w.is_visible().unwrap_or(false) && !w.is_minimized().unwrap_or(false)
                        })
                        .unwrap_or(false);
                    if !visible {
                        // The time a service became ready is recorded even with the window closed.
                        if mon_state.processes.awaits_ready() {
                            let pm = mon_state.processes.clone();
                            let _ = tokio::task::spawn_blocking(move || {
                                pm.refresh_detected_endpoints();
                            })
                            .await;
                        }
                        continue;
                    }
                    let (running, _) = mon_state.processes.running_and_crashed_counts();
                    if running == 0 {
                        continue;
                    }
                    let pm = mon_state.processes.clone();
                    let db = mon_state.db.clone();
                    let _ = tokio::task::spawn_blocking(move || {
                        pm.sample_all_memory(Some(&db));
                    })
                    .await;
                }
            });

            Ok(())
        })
        .on_menu_event(|app_handle, event| {
            #[cfg(target_os = "macos")]
            if event.id().as_ref() == "app_quit" {
                let intercepted = app_handle
                    .get_webview_window("main")
                    .is_some_and(|win| config_guard::intercept(&win.as_ref().window(), true));
                if !intercepted {
                    if let Some(st) = app_handle.try_state::<Arc<AppState>>() {
                        quit_gracefully(app_handle, &st);
                    } else {
                        app_handle.exit(0);
                    }
                }
            }
            #[cfg(not(target_os = "macos"))]
            let _ = (app_handle, event);
        })
        .on_window_event(|window, event| match event {
            WindowEvent::CloseRequested { api, .. } => {
                let st = window.state::<Arc<AppState>>();
                let close_to_tray = st.db.get_setting("close_to_tray", "true") != "false";
                if !is_quitting() && config_guard::intercept(window, !close_to_tray) {
                    api.prevent_close();
                    return;
                }
                if close_to_tray && !is_quitting() {
                    // Destroy the WebView2 window instead of merely hiding it so msedgewebview2.exe
                    // exits and releases ~145 MiB while managed services keep running in the tray.
                    save_main_window_bounds(window);
                    st.processes.pause_logs(true);
                    st.processes.watch_logs(HashMap::new());
                } else {
                    api.prevent_close();
                    quit_gracefully(window.app_handle(), &st);
                }
            }
            WindowEvent::ThemeChanged(theme) if window.label() == "main" => {
                let st = window.state::<Arc<AppState>>();
                if st.db.get_setting("theme", "dark") == "auto" {
                    tray::sync_window_background(window.app_handle(), *theme);
                }
            }
            WindowEvent::Destroyed if window.label() == "main" => {
                config_guard::reset(window);
                let st = window.state::<Arc<AppState>>();
                st.processes.pause_logs(true);
                st.processes.watch_logs(HashMap::new());
            }
            _ => {}
        })
        .invoke_handler(tauri::generate_handler![
            workflow_commands::get_workflow,
            workflow_commands::save_workflow,
            workflow_commands::run_set,
            workflow_commands::diagnose_service,
            workflow_commands::get_launch_plan,
            commands::get_overview,
            commands::get_settings,
            commands::update_settings,
            commands::list_system_fonts,
            commands::clear_activity_logs,
            commands::open_data_dir,
            commands::open_path_in_explorer,
            commands::list_projects,
            commands::create_project,
            commands::update_project,
            commands::delete_project,
            commands::scan_directory,
            commands::rescan_project,
            commands::export_project_bundle,
            commands::preview_project_bundle,
            commands::import_project_bundle,
            commands::list_services,
            commands::create_service,
            commands::batch_create_services,
            commands::update_service,
            commands::delete_service,
            commands::update_service_orders,
            commands::start_service,
            commands::stop_service,
            commands::restart_service,
            commands::run_service_prebuild,
            commands::run_service_build_action,
            commands::start_project,
            commands::stop_project,
            commands::stop_all_services,
            commands::get_runtime_snapshots,
            commands::list_git_branches,
            commands::get_launch_progress,
            updates::check_update,
            commands::get_service_logs,
            commands::clear_service_logs,
            commands::watch_logs,
            commands::export_service_logs,
            commands::inspect_service_architecture,
            commands::get_service_monitor,
            commands::scan_listening_ports,
            commands::kill_port_process,
            commands::list_toolchains,
            commands::detect_toolchains,
            commands::upsert_toolchain,
            commands::set_default_toolchain,
            commands::delete_toolchain,
            commands::list_secrets,
            commands::save_secret,
            commands::reveal_secret,
            commands::delete_secret,
        ])
        .build(tauri::generate_context!())
        .expect("error while building StackDock");

    app.run(move |app_handle, event| match event {
        RunEvent::ExitRequested { api, code, .. } => {
            let close_to_tray = app_handle
                .try_state::<Arc<AppState>>()
                .map(|st| st.db.get_setting("close_to_tray", "true") != "false")
                .unwrap_or(true);
            if should_keep_running_in_tray(code, is_quitting(), close_to_tray) {
                api.prevent_exit();
            }
        }
        RunEvent::Exit => {
            if let Some(st) = app_handle.try_state::<Arc<AppState>>() {
                st.processes.stop_all_blocking();
            }
        }
        #[cfg(target_os = "macos")]
        RunEvent::Reopen {
            has_visible_windows,
            ..
        } => {
            if !has_visible_windows {
                tray::reveal_main_window(app_handle);
            } else if let Some(win) = app_handle.get_webview_window("main") {
                let _ = win.unminimize();
                let _ = win.show();
                let _ = app_handle.show();
                let _ = win.set_focus();
            }
        }
        _ => {}
    });
}

#[cfg(test)]
mod tests {
    use std::fs;

    use crate::db::Database;
    use crate::secrets::{
        InMemorySecretStore, KeyringSecretStore, SecretStore, BACKEND_ENCRYPTED_FILE,
        BACKEND_MEMORY,
    };

    /// Regression test: guarantees `cargo build --release` bundles `frontend/dist` into the binary
    /// instead of falling back to `devUrl` (`127.0.0.1:5173`).
    #[test]
    fn embedded_frontend_assets_are_bundled_by_default() {
        const {
            assert!(
                cfg!(feature = "custom-protocol"),
                "default Cargo features must enable `custom-protocol` so release binaries embed frontend/dist"
            );
        }
    }

    #[test]
    fn sqlite_settings_activity_and_secret_meta_work() {
        let db = Database::open_in_memory().unwrap();
        assert_eq!(db.get_setting("theme", "dark"), "dark");
        assert_eq!(db.get_log_buffer_lines(), 3000);
        assert!(db.get_java_default_utf8());

        db.set_setting("theme", "light").unwrap();
        assert_eq!(db.get_setting("theme", "dark"), "light");

        assert_eq!(db.get_font_size("ui_font_size", 13, 12..=16), 13);
        db.set_setting("ui_font_size", "15").unwrap();
        assert_eq!(db.get_font_size("ui_font_size", 13, 12..=16), 15);
        db.set_setting("ui_font_size", "99").unwrap();
        assert_eq!(db.get_font_size("ui_font_size", 13, 12..=16), 13);

        db.record_activity("info", "test", "写入一条活动日志");
        assert_eq!(db.list_activity(10).unwrap().len(), 1);
        db.clear_activity().unwrap();
        assert!(db.list_activity(10).unwrap().is_empty());

        let meta = db
            .upsert_secret_meta("api_key", "OpenAI", BACKEND_ENCRYPTED_FILE)
            .unwrap();
        assert_eq!(meta.backend, BACKEND_ENCRYPTED_FILE);
        let listed = db.list_secret_metas().unwrap();
        assert_eq!(listed.len(), 1);
        assert_eq!(listed[0].backend, BACKEND_ENCRYPTED_FILE);
    }

    #[test]
    fn secret_store_memory_and_aes_file_fallback_roundtrip() {
        let mem = InMemorySecretStore::new();
        assert_eq!(mem.get("api_token"), None);
        assert_eq!(
            mem.set("api_token", "sk-secret-123").unwrap(),
            BACKEND_MEMORY
        );
        assert_eq!(mem.get("api_token").as_deref(), Some("sk-secret-123"));
        mem.delete("api_token").unwrap();
        assert_eq!(mem.get("api_token"), None);

        let dir = tempfile::tempdir().unwrap();
        let file_store = KeyringSecretStore::new_file_fallback_only(dir.path().to_path_buf());
        let backend = file_store.set("vault_key", "super-secret-value").unwrap();
        assert_eq!(backend, BACKEND_ENCRYPTED_FILE);

        let ciphertext = fs::read(dir.path().join("vault.enc")).unwrap();
        assert!(
            !ciphertext
                .windows(b"super-secret-value".len())
                .any(|w| w == b"super-secret-value"),
            "fallback vault must not contain plaintext secrets"
        );
        assert_eq!(
            file_store.get("vault_key").as_deref(),
            Some("super-secret-value")
        );

        file_store.delete("vault_key").unwrap();
        assert_eq!(file_store.get("vault_key"), None);
    }

    #[test]
    fn tray_lifecycle_and_window_bounds_guard_rules() {
        // Destroying the last window while close_to_tray is enabled must keep the tray host alive.
        assert!(super::should_keep_running_in_tray(None, false, true));
        // Explicit quit (quitting=true or app.exit(0)) or close_to_tray=false must allow exit.
        assert!(!super::should_keep_running_in_tray(Some(0), false, true));
        assert!(!super::should_keep_running_in_tray(None, true, true));
        assert!(!super::should_keep_running_in_tray(None, false, false));

        // Reject Windows minimized sentinel (-32000, -32000) and degenerate dimensions.
        assert_eq!(
            super::SavedWindowBounds::from_raw(-32000, -32000, 1140, 740, false),
            None
        );
        assert_eq!(
            super::SavedWindowBounds::from_raw(100, 100, 160, 28, false),
            None
        );
        // Accept valid multi-monitor negative coordinates and normal dimensions.
        assert_eq!(
            super::SavedWindowBounds::from_raw(-1200, 80, 1280, 820, false),
            Some(super::SavedWindowBounds {
                x: -1200,
                y: 80,
                width: 1280,
                height: 820,
                maximized: false,
            })
        );

        // Silent startup & single-instance wakeup rules.
        assert!(!super::should_start_silently::<_, &str>([], true));
        assert!(super::should_start_silently(["--autostart"], true));
        assert!(!super::should_start_silently(["--autostart"], false));
        assert!(super::should_start_silently(["--minimized"], false));

        // Second manual launch must reveal the existing tray window; silent autostart args must not.
        assert!(super::should_reveal_on_second_instance(
            ["stackdock.exe"],
            true
        ));
        assert!(!super::should_reveal_on_second_instance(
            ["stackdock.exe", "--autostart"],
            true
        ));
        assert!(super::should_reveal_on_second_instance(
            ["stackdock.exe", "--autostart"],
            false
        ));
        assert!(!super::should_reveal_on_second_instance(
            ["stackdock.exe", "--minimized"],
            false
        ));
    }
}

use std::sync::atomic::{AtomicBool, Ordering};
use std::sync::Arc;

use serde_json::json;
#[cfg(target_os = "macos")]
use tauri::menu::Submenu;
use tauri::menu::{Menu, MenuItem, PredefinedMenuItem};
use tauri::tray::TrayIconBuilder;
#[cfg(not(target_os = "macos"))]
use tauri::tray::{MouseButton, MouseButtonState, TrayIconEvent};
#[cfg(not(target_os = "macos"))]
use tauri::window::Color;
#[cfg(target_os = "macos")]
use tauri::window::{Effect, EffectState, EffectsBuilder};
use tauri::{
    AppHandle, Manager, PhysicalPosition, PhysicalSize, Theme, WebviewUrl, WebviewWindowBuilder,
};
#[cfg(target_os = "macos")]
use tauri::{LogicalPosition, TitleBarStyle};
use tracing::warn;

use crate::i18n::{is_en, tr};
use crate::state::AppState;

pub const TRAY_ID: &str = "stackdock-tray";
static RECREATING_MAIN: AtomicBool = AtomicBool::new(false);

struct RecreateGuard;

impl Drop for RecreateGuard {
    fn drop(&mut self) {
        RECREATING_MAIN.store(false, Ordering::Release);
    }
}

fn menu(app: &AppHandle, state: &AppState) -> tauri::Result<Menu<tauri::Wry>> {
    let show_item = MenuItem::with_id(
        app,
        "show",
        tr("打开主窗口", "Show StackDock"),
        true,
        None::<&str>,
    )?;
    let stop_all_item = MenuItem::with_id(
        app,
        "stop_all",
        tr("停止全部服务", "Stop All Services"),
        true,
        None::<&str>,
    )?;
    let refresh_item = MenuItem::with_id(
        app,
        "refresh",
        tr("刷新状态", "Refresh Status"),
        true,
        None::<&str>,
    )?;
    let sep = PredefinedMenuItem::separator(app)?;
    let quit_item = MenuItem::with_id(
        app,
        "quit",
        tr("退出并停止所有进程", "Quit & Stop All Processes"),
        true,
        None::<&str>,
    )?;

    let menu = Menu::with_items(app, &[&show_item, &stop_all_item, &refresh_item, &sep])?;
    for project in state.db.list_projects().unwrap_or_default() {
        let Ok(flow) = crate::workflow::Workflow::load(&state.db, &project.id) else {
            continue;
        };
        for name in flow.sets.keys() {
            let id = format!("set:{}:{name}", project.id);
            let prefix = tr("启动", "Start");
            let raw_text = format!("{prefix} · {} / {name}", project.name);
            #[cfg(windows)]
            let text = raw_text.replace('&', "&&");
            #[cfg(not(windows))]
            let text = raw_text;
            menu.append(&MenuItem::with_id(app, id, text, true, None::<&str>)?)?;
        }
    }
    menu.append(&quit_item)?;
    Ok(menu)
}

pub fn refresh_menu(app: &AppHandle, state: &AppState) {
    if let (Some(tray), Ok(new_menu)) = (app.tray_by_id(TRAY_ID), menu(app, state)) {
        let _ = tray.set_menu(Some(new_menu));
    }
    #[cfg(target_os = "macos")]
    refresh_macos_app_menu(app);
}

#[cfg(target_os = "macos")]
pub fn build_macos_app_menu(app: &AppHandle) -> tauri::Result<Menu<tauri::Wry>> {
    let app_quit = MenuItem::with_id(
        app,
        "app_quit",
        tr("退出 StackDock", "Quit StackDock"),
        true,
        Some("CmdOrCtrl+Q"),
    )?;
    let app_menu = Submenu::with_items(
        app,
        "StackDock",
        true,
        &[
            &PredefinedMenuItem::about(app, None, None)?,
            &PredefinedMenuItem::separator(app)?,
            &PredefinedMenuItem::services(app, None)?,
            &PredefinedMenuItem::separator(app)?,
            &PredefinedMenuItem::hide(app, None)?,
            &PredefinedMenuItem::hide_others(app, None)?,
            &PredefinedMenuItem::show_all(app, None)?,
            &PredefinedMenuItem::separator(app)?,
            &app_quit,
        ],
    )?;
    let edit_menu = Submenu::with_items(
        app,
        tr("编辑", "Edit"),
        true,
        &[
            &PredefinedMenuItem::undo(app, None)?,
            &PredefinedMenuItem::redo(app, None)?,
            &PredefinedMenuItem::separator(app)?,
            &PredefinedMenuItem::cut(app, None)?,
            &PredefinedMenuItem::copy(app, None)?,
            &PredefinedMenuItem::paste(app, None)?,
            &PredefinedMenuItem::select_all(app, None)?,
        ],
    )?;
    let window_menu = Submenu::with_items(
        app,
        tr("窗口", "Window"),
        true,
        &[
            &PredefinedMenuItem::minimize(app, None)?,
            &PredefinedMenuItem::maximize(app, None)?,
            &PredefinedMenuItem::separator(app)?,
            &PredefinedMenuItem::close_window(app, None)?,
        ],
    )?;
    Menu::with_items(app, &[&app_menu, &edit_menu, &window_menu])
}

#[cfg(target_os = "macos")]
pub fn refresh_macos_app_menu(app: &AppHandle) {
    if let Ok(m) = build_macos_app_menu(app) {
        let _ = app.set_menu(m);
    }
}

pub fn setup_tray(app: &AppHandle, state: Arc<AppState>) -> tauri::Result<()> {
    let menu = menu(app, &state)?;
    let mut builder = TrayIconBuilder::with_id(TRAY_ID)
        .menu(&menu)
        .tooltip("StackDock")
        .show_menu_on_left_click(cfg!(target_os = "macos"))
        .on_menu_event({
            let st = state.clone();
            move |app_handle, event| match event.id.as_ref() {
                "show" => reveal_main_window(app_handle),
                id if id.starts_with("set:") => {
                    let Some((project, name)) = id[4..].split_once(':') else {
                        return;
                    };
                    let (project, name, state) = (project.to_owned(), name.to_owned(), st.clone());
                    tauri::async_runtime::spawn(async move {
                        if let Err(e) =
                            crate::workflow_commands::execute(&state, &project, (&name, "start"))
                                .await
                        {
                            state.db.record_activity("error", "tray", &e.to_string());
                            state.emit("project-start-failed", json!(e.to_string()));
                        }
                    });
                }
                "stop_all" => {
                    let st_c = st.clone();
                    let app_c = app_handle.clone();
                    tauri::async_runtime::spawn(async move {
                        let _ = st_c.processes.stop_all(&st_c.db).await;
                        st_c.db.record_activity(
                            "warn",
                            "tray",
                            tr(
                                "通过系统托盘停止全部服务",
                                "Stopped all services from system tray",
                            ),
                        );
                        refresh_tray_tooltip(&app_c, &st_c);
                        st_c.emit("state-changed", json!({ "kind": "tray_stop_all" }));
                    });
                }
                "refresh" => {
                    st.db.record_activity(
                        "info",
                        "tray",
                        tr(
                            "通过系统托盘触发状态刷新",
                            "Triggered status refresh from system tray",
                        ),
                    );
                    refresh_tray_tooltip(app_handle, &st);
                    st.emit("state-changed", json!({ "kind": "tray_refresh" }));
                }
                "quit" => {
                    let intercepted = app_handle.get_webview_window("main").is_some_and(|win| {
                        crate::config_guard::intercept(&win.as_ref().window(), true)
                    });
                    if !intercepted {
                        crate::quit_gracefully(app_handle, &st);
                    }
                }
                _ => {}
            }
        })
        .on_tray_icon_event(|tray, event| {
            #[cfg(not(target_os = "macos"))]
            if let TrayIconEvent::Click {
                button: MouseButton::Left,
                button_state: MouseButtonState::Up,
                ..
            } = event
            {
                reveal_main_window(tray.app_handle());
            }
            #[cfg(target_os = "macos")]
            let _ = (tray, event);
        });

    if let Some(icon) = app.default_window_icon() {
        builder = builder.icon(icon.clone());
    }
    builder.build(app)?;
    refresh_tray_tooltip(app, &state);
    Ok(())
}

pub fn sync_window_theme(app: &AppHandle, theme: &str) {
    let Some(win) = app.get_webview_window("main") else {
        return;
    };
    let chosen = window_theme(theme);
    let _ = win.set_theme(chosen);
    let shown = chosen.unwrap_or_else(|| win.theme().unwrap_or(Theme::Dark));
    sync_window_background(app, shown);
}

/// The fixed window theme for a saved setting; `None` follows the system.
fn window_theme(setting: &str) -> Option<Theme> {
    match setting {
        "light" => Some(Theme::Light),
        "auto" => None,
        _ => Some(Theme::Dark),
    }
}

#[cfg(not(target_os = "macos"))]
fn background_for(theme: Theme) -> Color {
    if theme == Theme::Light {
        Color(234, 235, 238, 255)
    } else {
        Color(9, 10, 12, 255)
    }
}

/// Matches the native background behind the page, seen while it loads or the window resizes.
pub fn sync_window_background(app: &AppHandle, theme: Theme) {
    #[cfg(not(target_os = "macos"))]
    if let Some(win) = app.get_webview_window("main") {
        let _ = win.set_background_color(Some(background_for(theme)));
    }
    #[cfg(target_os = "macos")]
    let _ = (app, theme);
}

pub(crate) fn create_main_window(
    app: &AppHandle,
    apply_saved_bounds: bool,
) -> tauri::Result<tauri::WebviewWindow> {
    let theme_setting = app.state::<Arc<AppState>>().db.get_setting("theme", "dark");
    let chosen_theme = window_theme(&theme_setting);

    let builder = if let Some(cfg) = app.config().app.windows.iter().find(|w| w.label == "main") {
        WebviewWindowBuilder::from_config(app, cfg)?
    } else {
        WebviewWindowBuilder::new(app, "main", WebviewUrl::default())
            .title("StackDock")
            .inner_size(1140.0, 740.0)
            .min_inner_size(880.0, 580.0)
            .decorations(false)
            .resizable(true)
            .center()
    };

    #[cfg(target_os = "macos")]
    let builder = builder
        .decorations(true)
        .hidden_title(true)
        .transparent(true)
        .theme(chosen_theme)
        .title_bar_style(TitleBarStyle::Overlay)
        .traffic_light_position(LogicalPosition::new(18.0, 27.0))
        .effects(
            EffectsBuilder::new()
                .effect(Effect::Sidebar)
                .state(EffectState::FollowsWindowActiveState)
                .build(),
        );

    #[cfg(not(target_os = "macos"))]
    let builder = builder
        .theme(chosen_theme)
        .background_color(background_for(chosen_theme.unwrap_or(Theme::Dark)));

    let win = builder.visible(false).build()?;
    if chosen_theme.is_none() {
        // The system theme is only known once the window exists; it is still hidden here.
        sync_window_background(app, win.theme().unwrap_or(Theme::Dark));
    }
    if crate::is_quitting() {
        let _ = win.hide();
        return Ok(win);
    }

    if apply_saved_bounds {
        if let Some(bounds) = crate::saved_main_bounds() {
            if !bounds.maximized {
                let _ = win.set_size(PhysicalSize::new(bounds.width, bounds.height));
                if is_position_on_any_monitor(&win, bounds.x, bounds.y, bounds.width, bounds.height)
                {
                    let _ = win.set_position(PhysicalPosition::new(bounds.x, bounds.y));
                }
            }
            let _ = win.show();
            if bounds.maximized {
                let _ = win.maximize();
            }
        } else {
            let _ = win.show();
        }
    } else {
        let _ = win.show();
    }

    app.state::<Arc<AppState>>().processes.pause_logs(false);
    #[cfg(target_os = "macos")]
    let _ = app.show();
    let _ = win.set_focus();
    Ok(win)
}

pub fn reveal_main_window(app: &AppHandle) {
    if crate::is_quitting() {
        return;
    }
    if let Some(win) = app.get_webview_window("main") {
        let _ = win.unminimize();
        let _ = win.show();
        app.state::<Arc<AppState>>().processes.pause_logs(false);
        #[cfg(target_os = "macos")]
        let _ = app.show();
        let _ = win.set_focus();
        return;
    }

    if RECREATING_MAIN.swap(true, Ordering::AcqRel) {
        return;
    }

    // Spawn off the Win32 event loop thread: calling WebviewWindowBuilder::build synchronously
    // inside a tray or single-instance callback can deadlock WebView2 initialization on Windows.
    let app_handle = app.clone();
    std::thread::spawn(move || {
        let _guard = RecreateGuard;
        if crate::is_quitting() {
            return;
        }
        if let Some(win) = app_handle.get_webview_window("main") {
            let _ = win.unminimize();
            let _ = win.show();
            app_handle
                .state::<Arc<AppState>>()
                .processes
                .pause_logs(false);
            #[cfg(target_os = "macos")]
            let _ = app_handle.show();
            let _ = win.set_focus();
            return;
        }

        if let Err(err) = create_main_window(&app_handle, true) {
            warn!("failed to recreate main window from tray: {err}");
        }
    });
}

fn rect_has_visible_overlap(win: (i32, i32, u32, u32), monitor: (i32, i32, u32, u32)) -> bool {
    let (x, y, width, height) = win;
    let (mon_x, mon_y, mon_w, mon_h) = monitor;
    let left = i64::from(x);
    let top = i64::from(y);
    let right = left.saturating_add(i64::from(width));
    let bottom = top.saturating_add(i64::from(height));

    let m_left = i64::from(mon_x);
    let m_top = i64::from(mon_y);
    let m_right = m_left.saturating_add(i64::from(mon_w));
    let m_bottom = m_top.saturating_add(i64::from(mon_h));

    // Require at least 100px horizontal and 60px vertical overlap so titlebar stays reachable.
    (right.min(m_right) - left.max(m_left)) >= 100 && (bottom.min(m_bottom) - top.max(m_top)) >= 60
}

fn is_position_on_any_monitor(
    win: &tauri::WebviewWindow,
    x: i32,
    y: i32,
    width: u32,
    height: u32,
) -> bool {
    let Ok(monitors) = win.available_monitors() else {
        return true;
    };
    if monitors.is_empty() {
        return true;
    }
    monitors.into_iter().any(|m| {
        let mp = m.position();
        let ms = m.size();
        rect_has_visible_overlap((x, y, width, height), (mp.x, mp.y, ms.width, ms.height))
    })
}

pub fn refresh_tray_tooltip(app: &AppHandle, state: &AppState) {
    let (total_projects, total_services, total_jdks, _, _) =
        state.db.count_summary().unwrap_or((0, 0, 0, 0, 0));
    let (running, crashed) = state.processes.running_and_crashed_counts();
    let text = if is_en() {
        if crashed > 0 {
            format!(
                "StackDock\nRunning: {running} / {total_services} ({crashed} crashed) | Projects: {total_projects} | JDKs: {total_jdks}"
            )
        } else {
            format!(
                "StackDock\nRunning: {running} / {total_services} | Projects: {total_projects} | JDKs: {total_jdks}"
            )
        }
    } else if crashed > 0 {
        format!(
            "StackDock\n运行中：{running} / {total_services}（异常 {crashed}） | 项目：{total_projects} | JDK：{total_jdks}"
        )
    } else {
        format!(
            "StackDock\n运行中：{running} / {total_services} | 项目：{total_projects} | JDK：{total_jdks}"
        )
    };
    if let Some(tray) = app.tray_by_id(TRAY_ID) {
        let _ = tray.set_tooltip(Some(text));
    }
}

#[cfg(test)]
mod tests {
    use super::rect_has_visible_overlap;

    #[test]
    fn monitor_overlap_handles_negative_and_extreme_coordinates_without_overflow() {
        // Window on a secondary monitor located to the left of the primary display.
        assert!(rect_has_visible_overlap(
            (-1600, 100, 1140, 740),
            (-1920, 0, 1920, 1080)
        ));
        // Completely off-screen extreme negative coordinates must not underflow i32.
        assert!(!rect_has_visible_overlap(
            (i32::MIN, i32::MIN, 1140, 740),
            (0, 0, 1920, 1080)
        ));
        // Barely overlapping (< 100px wide) is rejected so titlebar stays reachable.
        assert!(!rect_has_visible_overlap(
            (1850, 100, 1140, 740),
            (0, 0, 1920, 1080)
        ));
    }
}

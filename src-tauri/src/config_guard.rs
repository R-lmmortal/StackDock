use std::sync::atomic::{AtomicBool, Ordering};
use std::sync::Arc;

use crate::state::AppState;
use tauri::{AppHandle, Listener, Manager, Window};
use tauri_plugin_dialog::{DialogExt, MessageDialogButtons, MessageDialogKind};

#[derive(Default)]
struct Guard {
    dirty: AtomicBool,
    prompting: AtomicBool,
}

impl Guard {
    fn begin(&self) -> bool {
        self.dirty.load(Ordering::Acquire) && !self.prompting.swap(true, Ordering::AcqRel)
    }

    fn finish(&self, discard: bool) {
        if discard {
            self.dirty.store(false, Ordering::Release);
        }
        self.prompting.store(false, Ordering::Release);
    }
}

pub(crate) fn install(app: &AppHandle) {
    app.manage(Guard::default());
    let handle = app.clone();
    app.listen("service-config-dirty", move |event| {
        if let Ok(dirty) = serde_json::from_str::<bool>(event.payload()) {
            handle
                .state::<Guard>()
                .dirty
                .store(dirty, Ordering::Release);
        }
    });
}

pub(crate) fn reset(window: &Window) {
    window.state::<Guard>().finish(true);
}

// 确认前保持窗口和日志订阅不变。确认后复用原有关闭及退出流程。
pub(crate) fn intercept(window: &Window, quit: bool) -> bool {
    let guard = window.state::<Guard>();
    if !guard.begin() {
        return guard.prompting.load(Ordering::Acquire);
    }
    let action = if quit {
        crate::i18n::tr("退出并停止所有服务", "quit and stop all services")
    } else {
        crate::i18n::tr("关闭窗口", "close the window")
    };
    let target = window.clone();
    window
        .dialog()
        .message(crate::tf!(
            "服务配置有未保存的修改。放弃修改并{action}？",
            "Service configuration has unsaved changes. Discard changes and {action}?"
        ))
        .title(crate::i18n::tr(
            "StackDock · 未保存的配置",
            "StackDock · Unsaved Configuration",
        ))
        .parent(window)
        .kind(MessageDialogKind::Warning)
        .buttons(MessageDialogButtons::OkCancelCustom(
            crate::i18n::tr("放弃修改", "Discard Changes").into(),
            crate::i18n::tr("继续编辑", "Keep Editing").into(),
        ))
        .show(move |discard| {
            target.state::<Guard>().finish(discard);
            if !discard {
                return;
            }
            if quit {
                let state = target.state::<Arc<AppState>>();
                crate::quit_gracefully(target.app_handle(), &state);
            } else if target.close().is_err() {
                target.state::<Guard>().dirty.store(true, Ordering::Release);
            }
        });
    true
}

#[test]
fn cancel_keeps_guard_armed_and_discard_allows_reentry() {
    let guard = Guard::default();
    assert!(!guard.begin());
    guard.dirty.store(true, Ordering::Release);
    assert!(guard.begin());
    assert!(!guard.begin());
    guard.finish(false);
    assert!(guard.begin());
    guard.finish(true);
    assert!(!guard.begin());
}

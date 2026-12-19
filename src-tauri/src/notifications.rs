use crate::{i18n::tr, state::AppState};
use serde_json::Value;
use tauri::{AppHandle, Manager};
use tauri_plugin_notification::NotificationExt;

fn alert<'a>(event: &str, payload: &'a Value) -> Option<(&'static str, Option<&'a str>)> {
    match event {
        "service-status" if payload["status"] == "crashed" => Some((
            tr("服务异常退出", "Service crashed"),
            payload["service_id"].as_str(),
        )),
        "service-unhealthy" => Some((
            tr("服务健康检查失败", "Service unhealthy"),
            payload.as_str(),
        )),
        "project-start-failed" => Some((
            tr(
                "批量启动中止，请查看服务日志",
                "Batch stopped. Check service logs.",
            ),
            None,
        )),
        _ => None,
    }
}

pub(super) fn handle(app: &AppHandle, state: &AppState, event: &str, payload: &Value) {
    let Some((message, id)) = alert(event, payload) else {
        return;
    };
    if state.db.get_setting("notifications", "false") != "true"
        || app
            .get_webview_window("main")
            .is_some_and(|w| w.is_focused().unwrap_or(false))
    {
        return;
    }
    // Never include log lines, command arguments, URLs or batch error messages.
    let body = id
        .and_then(|id| state.db.get_service(id).ok().flatten())
        .map(|svc| format!("{} · {message}", svc.name))
        .unwrap_or_else(|| message.into());
    if let Err(error) = app
        .notification()
        .builder()
        .title("StackDock")
        .body(body)
        .show()
    {
        tracing::warn!(%error, "notification dispatch failed");
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use serde_json::json;
    #[test]
    fn no_retry_or_manual_stop_alerts_and_no_batch_error_details() {
        for status in ["starting", "running", "stopping", "stopped"] {
            assert!(alert("service-status", &json!({"status":status})).is_none());
        }
        assert_eq!(
            alert(
                "service-status",
                &json!({"status":"crashed","service_id":"a"})
            )
            .unwrap()
            .1,
            Some("a")
        );
        assert!(!alert("project-start-failed", &json!("private"))
            .unwrap()
            .0
            .contains("private"));
    }
}

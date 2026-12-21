//! Architecture inspector, live monitor and port radar.

use super::*;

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

// Port radar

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

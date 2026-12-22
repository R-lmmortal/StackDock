//! Starting and stopping services and projects, launch progress and logs.

use super::*;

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

/// Branch currently checked out in each service's working directory, keyed by service id.
/// Services outside a Git repository are left out.
#[tauri::command]
pub async fn list_git_branches(
    state: State<'_, Arc<AppState>>,
) -> AppResult<std::collections::BTreeMap<String, String>> {
    let services = state.db.list_services(None)?;
    tokio::task::spawn_blocking(move || {
        services
            .into_iter()
            .filter_map(|s| Some((s.id, crate::git::current_branch(Path::new(&s.working_dir))?)))
            .collect()
    })
    .await
    .map_err(|e| {
        AppError::Internal(crate::tf!(
            "读取 Git 分支异常：{e}",
            "Failed to read Git branches: {e}"
        ))
    })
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

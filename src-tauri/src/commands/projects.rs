//! Project CRUD, directory scans, rescans and project bundle export/import.

use super::*;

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

// Directory scans, rescans and project bundles

#[tauri::command]
pub async fn scan_directory(
    state: State<'_, Arc<AppState>>,
    path: String,
) -> AppResult<ScanResult> {
    let pb = PathBuf::from(path.trim());
    let shared = state.inner().clone();
    tokio::task::spawn_blocking(move || rescan::scan(&shared.db, &pb))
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

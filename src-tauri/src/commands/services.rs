//! Service CRUD and ordering.

use super::*;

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

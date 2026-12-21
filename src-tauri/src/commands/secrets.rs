//! Secrets vault (OS keyring with an AES-256-GCM encrypted-file fallback).

use super::*;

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

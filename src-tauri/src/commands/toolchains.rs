//! Toolchain listing, detection and editing.

use super::*;

#[tauri::command]
pub fn list_toolchains(
    state: State<'_, Arc<AppState>>,
    kind: Option<String>,
) -> AppResult<Vec<Toolchain>> {
    state.db.list_toolchains(kind.as_deref())
}

#[tauri::command]
pub async fn detect_toolchains(state: State<'_, Arc<AppState>>) -> AppResult<Vec<Toolchain>> {
    let discovered = tokio::task::spawn_blocking(toolchain::detect_local_toolchains)
        .await
        .map_err(|e| {
            AppError::Internal(crate::tf!(
                "探测本机工具链失败：{e}",
                "Failed to detect local toolchains: {e}"
            ))
        })?;

    let mut saved_count = 0usize;
    for item in discovered {
        if item.version.is_empty() {
            state.db.record_activity(
                "warn",
                "toolchain",
                &crate::tf!(
                    "未能确认版本，已跳过 {}",
                    "Skipped {} (could not verify version)",
                    item.home_path
                ),
            );
            continue;
        }
        let home_path = item.home_path.clone();
        match state.db.upsert_toolchain(item) {
            Ok(_) => saved_count += 1,
            Err(err) => {
                tracing::warn!(
                    home_path = %home_path,
                    error = %err,
                    "failed to save detected toolchain"
                );
            }
        }
    }

    state.db.record_activity(
        "info",
        "toolchain",
        &crate::tf!(
            "自动探测完成，已同步 {saved_count} 个本机工具链",
            "Auto-detect finished, synced {saved_count} local toolchain(s)"
        ),
    );
    state.emit("state-changed", json!({ "kind": "toolchains" }));
    state.db.list_toolchains(None)
}

#[tauri::command]
pub async fn upsert_toolchain(
    state: State<'_, Arc<AppState>>,
    mut input: ToolchainUpsertIn,
) -> AppResult<Toolchain> {
    // Normalize adb inputs even when the user entered a version manually.
    let kind_c = input.kind.trim().to_ascii_lowercase();
    let is_adb = kind_c == "adb";
    let path_c = PathBuf::from(input.home_path.trim());
    if is_adb || (input.version.trim().is_empty() && path_c.exists()) {
        if let Some(probed) =
            tokio::task::spawn_blocking(move || toolchain::probe_toolchain_path(&kind_c, &path_c))
                .await
                .map_err(|e| AppError::Internal(e.to_string()))?
        {
            input.version = probed.version;
            input.home_path = probed.home_path;
            if input.name.trim().is_empty() {
                input.name = probed.name;
            }
        } else if is_adb {
            return Err(AppError::BadRequest(
                tr(
                    "未找到可用的 adb，请选择 Android SDK 或 platform-tools 目录",
                    "No working adb found. Select the Android SDK or platform-tools directory.",
                )
                .into(),
            ));
        }
    }

    let tc = state.db.upsert_toolchain(input)?;
    state.db.record_activity(
        "info",
        "toolchain",
        &crate::tf!(
            "已保存工具链：{} ({})",
            "Saved toolchain: {} ({})",
            tc.name,
            tc.kind
        ),
    );
    state.emit("state-changed", json!({ "kind": "toolchains" }));
    Ok(tc)
}

#[tauri::command]
pub fn set_default_toolchain(state: State<'_, Arc<AppState>>, id: String) -> AppResult<Toolchain> {
    let tc = state.db.set_default_toolchain(&id)?;
    state.db.record_activity(
        "info",
        "toolchain",
        &crate::tf!(
            "已设 {} 为全局默认 {}",
            "Set {} as global default {}",
            tc.name,
            tc.kind.to_uppercase()
        ),
    );
    state.emit("state-changed", json!({ "kind": "toolchains" }));
    Ok(tc)
}

#[tauri::command]
pub fn delete_toolchain(state: State<'_, Arc<AppState>>, id: String) -> AppResult<()> {
    let name = state
        .db
        .get_toolchain(&id)?
        .map(|t| t.name)
        .unwrap_or_else(|| id.clone());
    state.db.delete_toolchain(&id)?;
    state.db.record_activity(
        "warn",
        "toolchain",
        &crate::tf!("移除工具链：{name}", "Removed toolchain: {name}"),
    );
    state.emit("state-changed", json!({ "kind": "toolchains" }));
    Ok(())
}

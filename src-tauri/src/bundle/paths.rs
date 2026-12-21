//! Converting paths to project-relative form on export and anchoring them safely on import.

use super::*;

pub(super) fn relativize_path(project_root: &str, target: &str) -> Option<String> {
    let root_norm = normalize_compare_path(project_root);
    let target_norm = normalize_compare_path(target);
    if root_norm.is_empty() || target_norm.is_empty() {
        return None;
    }
    let root_trimmed = root_norm.trim_end_matches('/');
    let target_trimmed = target_norm.trim_end_matches('/');
    if target_trimmed == root_trimmed {
        return Some(".".into());
    }
    let rest = target_trimmed.strip_prefix(root_trimmed)?;
    let rel = rest.strip_prefix('/')?;
    // Recover original casing from raw path suffix when possible (guard UTF-8 char boundary).
    let raw_slash = target.trim().replace('\\', "/");
    let raw_trimmed = raw_slash.trim_end_matches('/');
    if let Some(start) = raw_trimmed.len().checked_sub(rel.len()) {
        if let Some(suffix) = raw_trimmed.get(start..) {
            if suffix.eq_ignore_ascii_case(rel) {
                return Some(suffix.to_string());
            }
        }
    }
    Some(rel.to_string())
}

pub(super) fn validate_and_anchor_rel_path(
    target_root: &Path,
    raw_rel: &str,
) -> AppResult<PathBuf> {
    let trimmed = raw_rel.trim().replace('\\', "/");
    if trimmed.is_empty() || trimmed == "." {
        return Ok(target_root.to_path_buf());
    }
    let rel_path = Path::new(&trimmed);
    if rel_path.is_absolute() {
        return Err(AppError::BadRequest(crate::tf!(
            "配置包包含非法绝对路径：{raw_rel}",
            "Bundle contains a disallowed absolute path: {raw_rel}"
        )));
    }
    let mut anchored = target_root.to_path_buf();
    for comp in rel_path.components() {
        match comp {
            Component::CurDir => {}
            Component::Normal(seg) => anchored.push(seg),
            Component::ParentDir | Component::RootDir | Component::Prefix(_) => {
                return Err(AppError::BadRequest(crate::tf!(
                    "配置包包含越界相对路径：{raw_rel}",
                    "Bundle contains a path traversal segment: {raw_rel}"
                )));
            }
        }
    }
    Ok(anchored)
}

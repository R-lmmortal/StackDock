//! Auto-discovery of installed toolchains: probes every candidate once, deduplicated by real path.

use super::*;

fn dedup_key(kind: &str, home_path: &str) -> String {
    let canonical = fs::canonicalize(home_path)
        .map(|p| {
            let s = p.to_string_lossy().to_string();
            s.strip_prefix(r"\\?\").unwrap_or(&s).to_string()
        })
        .unwrap_or_else(|_| home_path.to_string());
    #[cfg(windows)]
    {
        format!("{kind}::{}", canonical.to_ascii_lowercase())
    }
    #[cfg(not(windows))]
    {
        format!("{kind}::{canonical}")
    }
}

/// Scans standard system locations, environment variables, PATH, and JetBrains `.jdks`
/// to auto-discover locally installed JDK / Maven / Gradle / Node / Python / Go toolchains.
pub fn detect_local_toolchains() -> Vec<ToolchainUpsertIn> {
    let mut results = Vec::new();
    let mut seen = HashSet::new();

    let mut try_add = |kind: &str, path: &Path| {
        let home = normalize_home_dir(path);
        if !home.is_dir() || !seen.insert(dedup_key(kind, &home.to_string_lossy())) {
            return;
        }
        if let Some(mut item) = probe_toolchain_path(kind, &home) {
            // Strip Windows extended path prefix if present
            if let Some(stripped) = item.home_path.strip_prefix(r"\\?\") {
                item.home_path = stripped.to_string();
            }
            results.push(item);
        }
    };

    let user_home = directories::UserDirs::new().map(|u| u.home_dir().to_path_buf());

    for p in jdk_candidates(&user_home) {
        try_add("jdk", &p);
    }

    for p in maven_candidates(&user_home) {
        try_add("maven", &p);
    }

    for p in gradle_candidates(&user_home) {
        try_add("gradle", &p);
    }

    for p in node_candidates(&user_home) {
        try_add("node", &p);
    }

    for p in python_candidates(&user_home) {
        try_add("python", &p);
    }

    for p in go_candidates(&user_home) {
        try_add("go", &p);
    }

    results
}

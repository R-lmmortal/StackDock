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

/// Scans standard system locations, environment variables, PATH, JetBrains `.jdks` and version
/// managers to auto-discover locally installed JDK / Maven / Gradle / Node / Python / Go / ADB toolchains.
pub fn detect_local_toolchains() -> Vec<ToolchainUpsertIn> {
    let user_home = directories::UserDirs::new().map(|u| u.home_dir().to_path_buf());
    let var = |name: &str| {
        env::var_os(name)
            .filter(|v| !v.is_empty())
            .map(PathBuf::from)
    };
    let managers = ManagerEnv {
        home: user_home.as_deref(),
        var: &var,
        system_conda_roots: conda::SYSTEM_ROOTS,
    };

    let mut results = Vec::new();
    for (kind, candidates) in [
        ("jdk", jdk_candidates(&user_home)),
        ("maven", maven_candidates(&user_home)),
        ("gradle", gradle_candidates(&user_home)),
        ("node", node_candidates()),
        ("python", python_candidates(&user_home)),
        ("go", go_candidates(&user_home)),
    ] {
        let managed = managed_candidates(kind, &managers);
        results.extend(
            distinct_homes(kind, candidates, managed)
                .iter()
                .filter_map(|home| probe_toolchain_path(kind, home)),
        );
    }
    // A standalone adb lives in an executable directory. Generic home
    // normalization would strip a trailing bin and probe the wrong directory.
    let mut seen_adb = HashSet::new();
    for dir in android::candidates() {
        if seen_adb.insert(dedup_key("adb", &dir.to_string_lossy())) {
            if let Some(item) = android::probe(&dir) {
                results.push(item);
            }
        }
    }
    for item in &mut results {
        // Strip Windows extended path prefix if present
        if let Some(stripped) = item.home_path.strip_prefix(r"\\?\") {
            item.home_path = stripped.to_string();
        }
    }
    results
}

/// One home per real directory, in discovery order. `JAVA_HOME` and the like may name a manager's
/// link to the active version; that link moves on the next switch, so the version's own directory
/// is used instead.
pub(super) fn distinct_homes(
    kind: &str,
    candidates: Vec<PathBuf>,
    managed: Vec<PathBuf>,
) -> Vec<PathBuf> {
    let resolve = |path: &PathBuf| {
        let home = normalize_home_dir(path);
        let key = dedup_key(kind, &home.to_string_lossy());
        home.is_dir().then_some((key, home))
    };
    let mut version_dirs = HashMap::new();
    for (key, home) in managed.iter().filter_map(resolve) {
        version_dirs.entry(key).or_insert(home);
    }
    let mut seen = HashSet::new();
    candidates
        .iter()
        .chain(&managed)
        .filter_map(resolve)
        .filter(|(key, _)| seen.insert(key.clone()))
        .map(|(key, home)| version_dirs.get(&key).cloned().unwrap_or(home))
        .collect()
}

//! Per-module facts: role classification, source statistics, build output and latest artifact.

use super::*;

const MAX_SOURCE_SCAN_FILES: usize = 400;

pub(super) fn classify_module_role(
    name: &str,
    is_runnable: bool,
    is_frontend: bool,
) -> (&'static str, &'static str) {
    use crate::i18n::tr;
    if is_frontend {
        return ("frontend", tr("前端工程", "Frontend"));
    }
    let lower = name.to_ascii_lowercase();
    if is_runnable
        || matches!(
            lower.as_str(),
            "start" | "starter" | "bootstrap" | "boot" | "launcher" | "main"
        )
        || lower.ends_with("-start")
        || lower.ends_with("-starter")
        || lower.ends_with("-bootstrap")
        || lower.ends_with("-launcher")
    {
        return ("entry", tr("启动入口", "Entrypoint"));
    }
    if lower.contains("controller")
        || lower.contains("adapter")
        || lower.ends_with("-web")
        || lower.ends_with("-rest")
        || lower.ends_with("-api")
        || lower.contains("gateway")
        || lower.ends_with("-bff")
    {
        return ("adapter", tr("接口适配层", "API / Adapter"));
    }
    if lower.ends_with("-app")
        || lower.contains("application")
        || lower.ends_with("-biz")
        || lower.ends_with("-usecase")
        || lower.ends_with("-service")
    {
        return ("app", tr("应用编排层", "Application"));
    }
    if lower.contains("domain")
        || lower.ends_with("-model")
        || lower.ends_with("-entity")
        || lower.ends_with("-core")
    {
        return ("domain", tr("领域核心层", "Domain Core"));
    }
    if lower.contains("infrastructure")
        || lower.contains("infra")
        || lower.ends_with("-dao")
        || lower.ends_with("-dal")
        || lower.contains("repository")
        || lower.contains("mapper")
        || lower.contains("persistence")
    {
        return ("infrastructure", tr("基础设施层", "Infrastructure"));
    }
    if lower.contains("client")
        || lower.contains("sdk")
        || lower.contains("facade")
        || lower.ends_with("-dto")
        || lower.contains("contract")
        || lower.contains("feign")
    {
        return ("client", tr("契约/客户端", "Client / Contract"));
    }
    if lower.contains("common")
        || lower.contains("shared")
        || lower.ends_with("-base")
        || lower.ends_with("-util")
        || lower.ends_with("-utils")
        || lower.ends_with("-kit")
    {
        return ("common", tr("公共基础库", "Common / Shared"));
    }
    ("module", tr("业务模块", "Module"))
}

pub(super) fn scan_module_source_stats(
    mod_dir: &Path,
    started_at: Option<SystemTime>,
) -> (u32, bool, Option<SystemTime>) {
    let mut roots = Vec::new();
    let mut visited_dirs: HashSet<String> = HashSet::new();
    // Go keeps packages anywhere in the module, so `app/` or `src/` is never the whole source tree.
    let source_roots: &[&str] = if mod_dir.join("go.mod").is_file() {
        &[]
    } else {
        &["src/main", "src", "app", "pages"]
    };
    for &rel in source_roots {
        let p = mod_dir.join(rel);
        if p.is_dir() && visited_dirs.insert(normalize_path_key(&p)) {
            roots.push(p);
            if rel == "src/main" {
                break;
            }
        }
    }
    if roots.is_empty() && mod_dir.is_dir() {
        visited_dirs.insert(normalize_path_key(mod_dir));
        roots.push(mod_dir.to_path_buf());
    } else if mod_dir.is_dir() {
        // Prevent upward symlinks (e.g. `src/main/loop -> ../..`) from escaping into `mod_dir`.
        visited_dirs.insert(normalize_path_key(mod_dir));
    }

    let threshold = started_at.map(|t| t + Duration::from_secs(2));
    let mut count = 0u32;
    let mut visited = 0usize;
    let mut modified_after_start = false;
    let mut latest: Option<SystemTime> = None;

    while let Some(dir) = roots.pop() {
        let Ok(entries) = fs::read_dir(&dir) else {
            continue;
        };
        for entry in entries.flatten() {
            visited += 1;
            if visited > MAX_SOURCE_SCAN_FILES {
                return (count, modified_after_start, latest);
            }
            let path = entry.path();
            if path.is_dir() {
                if !is_ignored_dir(&path) && visited_dirs.insert(normalize_path_key(&path)) {
                    roots.push(path);
                }
                continue;
            }
            let ext = path
                .extension()
                .and_then(|e| e.to_str())
                .map(|s| s.to_ascii_lowercase())
                .unwrap_or_default();
            if matches!(
                ext.as_str(),
                "java"
                    | "kt"
                    | "groovy"
                    | "scala"
                    | "ts"
                    | "tsx"
                    | "js"
                    | "jsx"
                    | "vue"
                    | "py"
                    | "go"
                    | "svelte"
                    | "yml"
                    | "yaml"
                    | "properties"
                    | "xml"
            ) {
                if matches!(
                    ext.as_str(),
                    "java"
                        | "kt"
                        | "groovy"
                        | "scala"
                        | "ts"
                        | "tsx"
                        | "js"
                        | "jsx"
                        | "vue"
                        | "svelte"
                        | "py"
                        | "go"
                ) {
                    count += 1;
                }
                if let Ok(mtime) = entry.metadata().and_then(|m| m.modified()) {
                    if latest.map(|l| mtime > l).unwrap_or(true) {
                        latest = Some(mtime);
                    }
                    if let Some(th) = threshold {
                        if mtime > th {
                            modified_after_start = true;
                        }
                    }
                }
            }
        }
    }

    (count, modified_after_start, latest)
}

pub(super) fn has_module_build_output(mod_dir: &Path) -> bool {
    for rel in [
        "build/classes",
        "build/libs",
        "target/classes",
        "dist",
        ".next",
        ".nuxt",
    ] {
        let p = mod_dir.join(rel);
        if p.is_dir() {
            if let Ok(mut it) = fs::read_dir(&p) {
                if it.next().is_some() {
                    return true;
                }
            }
        }
    }
    false
}

pub(super) fn is_go_binary(path: &Path, meta: &fs::Metadata) -> bool {
    if !meta.is_file() {
        return false;
    }
    let Some(name) = path.file_name().and_then(|n| n.to_str()) else {
        return false;
    };
    if name.starts_with('.') {
        return false;
    }
    #[cfg(windows)]
    {
        path.extension()
            .and_then(|e| e.to_str())
            .is_some_and(|ext| ext.eq_ignore_ascii_case("exe"))
    }
    #[cfg(unix)]
    {
        use std::os::unix::fs::PermissionsExt;
        path.extension().is_none() && (meta.permissions().mode() & 0o111 != 0)
    }
    #[cfg(not(any(windows, unix)))]
    {
        path.extension().is_none()
    }
}

pub(super) fn has_go_binary_in_dir(dir: &Path) -> bool {
    let Ok(entries) = fs::read_dir(dir) else {
        return false;
    };
    entries.flatten().any(|entry| {
        let path = entry.path();
        entry
            .metadata()
            .map(|meta| is_go_binary(&path, &meta))
            .unwrap_or(false)
    })
}

pub(super) fn find_latest_artifact(
    module_dir: &Path,
    service: &Service,
    started_at: Option<SystemTime>,
) -> Option<ArtifactInfo> {
    let threshold = started_at.map(|t| t + Duration::from_secs(2));
    let mut best: Option<(SystemTime, PathBuf, u64)> = None;

    if service.kind == "java_jar" {
        let wd = PathBuf::from(&service.working_dir);
        if let Some(jar_token) = service
            .command
            .split_whitespace()
            .skip_while(|t| *t != "-jar")
            .nth(1)
        {
            let clean = jar_token.trim_matches(['"', '\'']);
            let p = if Path::new(clean).is_absolute() {
                PathBuf::from(clean)
            } else {
                wd.join(clean)
            };
            if let Ok(meta) = fs::metadata(&p) {
                if meta.is_file() {
                    if let Ok(mtime) = meta.modified() {
                        best = Some((mtime, p, meta.len()));
                    }
                }
            }
        }
    }

    // The "package" build action writes Go binaries to `bin/` under the working directory.
    if service.kind == "go" {
        for entry in fs::read_dir(Path::new(&service.working_dir).join("bin"))
            .into_iter()
            .flatten()
            .flatten()
        {
            let path = entry.path();
            let Ok(meta) = entry.metadata() else {
                continue;
            };
            if let Ok(mtime) = meta.modified() {
                if is_go_binary(&path, &meta) && best.as_ref().is_none_or(|(b, _, _)| mtime > *b) {
                    best = Some((mtime, path, meta.len()));
                }
            }
        }
    }

    for rel in ["build/libs", "target"] {
        let dir = module_dir.join(rel);
        let Ok(entries) = fs::read_dir(&dir) else {
            continue;
        };
        for entry in entries.flatten() {
            let path = entry.path();
            if !path.is_file() {
                continue;
            }
            let Some(fname) = path.file_name().and_then(|n| n.to_str()) else {
                continue;
            };
            let lower = fname.to_ascii_lowercase();
            if !lower.ends_with(".jar")
                || lower.ends_with("-plain.jar")
                || lower.ends_with("-sources.jar")
                || lower.ends_with("-javadoc.jar")
                || lower.ends_with("-tests.jar")
                || lower.ends_with(".jar.original")
            {
                continue;
            }
            if let Ok(meta) = entry.metadata() {
                if let Ok(mtime) = meta.modified() {
                    if best.as_ref().map(|(b, _, _)| mtime > *b).unwrap_or(true) {
                        best = Some((mtime, path, meta.len()));
                    }
                }
            }
        }
    }

    let (mtime, path, len) = best?;
    let name = path
        .file_name()
        .and_then(|n| n.to_str())
        .unwrap_or("app.jar")
        .to_string();
    let size_mb = ((len as f64 / (1024.0 * 1024.0)) * 100.0).round() / 100.0;
    Some(ArtifactInfo {
        name,
        path: display_path(&path),
        size_mb,
        updated_at: system_time_to_iso(mtime),
        is_newer_than_start: threshold.map(|th| mtime > th).unwrap_or(false),
    })
}

use std::collections::HashSet;
use std::fs;
use std::path::{Path, PathBuf};
use std::sync::OnceLock;

use regex::Regex;
use serde_json::Value;

use crate::error::{AppError, AppResult};
use crate::models::{ScanResult, ScannedServiceCandidate};

const IGNORED_DIRS: [&str; 17] = [
    "node_modules",
    ".git",
    "target",
    "build",
    "dist",
    "out",
    ".idea",
    ".vscode",
    ".gradle",
    ".mvn",
    "__pycache__",
    "vendor",
    "venv",
    "env",
    "site-packages",
    "htmlcov",
    "eggs",
];

pub(crate) fn normalize_path_key(path: &Path) -> String {
    let raw = fs::canonicalize(path)
        .unwrap_or_else(|_| path.to_path_buf())
        .to_string_lossy()
        .to_string();
    let stripped = raw.strip_prefix(r"\\?\").unwrap_or(&raw);
    #[cfg(windows)]
    {
        stripped.to_ascii_lowercase()
    }
    #[cfg(not(windows))]
    {
        stripped.to_string()
    }
}

pub(crate) fn display_path(path: &Path) -> String {
    let s = path.to_string_lossy().to_string();
    s.strip_prefix(r"\\?\").unwrap_or(&s).to_string()
}

pub(crate) fn is_ignored_dir(path: &Path) -> bool {
    path.file_name()
        .and_then(|n| n.to_str())
        .map(|name| {
            name.starts_with('.')
                || IGNORED_DIRS
                    .iter()
                    .any(|ign| ign.eq_ignore_ascii_case(name))
        })
        .unwrap_or(false)
}

// -----------------------------------------------------------------------------
// Java / Kotlin Main Entry-Point Scanner (prevents library/DDD layer false positives)
// -----------------------------------------------------------------------------

#[derive(Debug, Clone)]
pub(crate) struct JavaEntryPoint {
    pub class_name: String,
    pub full_class_name: String,
    pub file_rel_path: String,
    pub is_spring_boot: bool,
}

fn extract_java_package(content: &str) -> Option<String> {
    static RE_PKG: OnceLock<Regex> = OnceLock::new();
    let re = RE_PKG.get_or_init(|| Regex::new(r"(?m)^\s*package\s+([A-Za-z0-9_.]+)\s*;?").unwrap());
    re.captures(content).map(|c| c[1].trim().to_string())
}

pub(crate) fn find_java_main_entry(module_dir: &Path) -> Option<JavaEntryPoint> {
    const MAX_JAVA_SCAN_DIRS: usize = 500;
    let mut stack: Vec<PathBuf> = Vec::new();
    let mut visited_dirs: HashSet<String> = HashSet::new();
    visited_dirs.insert(normalize_path_key(module_dir));
    for rel in ["src/main/java", "src/main/kotlin"] {
        let p = module_dir.join(rel);
        if p.is_dir() && visited_dirs.insert(normalize_path_key(&p)) {
            stack.push(p);
        }
    }
    if stack.is_empty() {
        return None;
    }

    let mut visited_files = 0usize;
    let mut scanned_dirs = 0usize;
    let mut fallback_main: Option<JavaEntryPoint> = None;

    while let Some(dir) = stack.pop() {
        scanned_dirs += 1;
        if scanned_dirs > MAX_JAVA_SCAN_DIRS {
            break;
        }
        let Ok(entries) = fs::read_dir(&dir) else {
            continue;
        };
        for entry in entries.flatten() {
            let path = entry.path();
            if path.is_dir() {
                if !is_ignored_dir(&path) && visited_dirs.insert(normalize_path_key(&path)) {
                    stack.push(path);
                }
                continue;
            }
            let Some(ext) = path.extension().and_then(|e| e.to_str()) else {
                continue;
            };
            if !ext.eq_ignore_ascii_case("java") && !ext.eq_ignore_ascii_case("kt") {
                continue;
            }

            visited_files += 1;
            if visited_files > 300 {
                return fallback_main;
            }

            // Skip unusually large generated files (> 128 KiB)
            if entry.metadata().map(|m| m.len() > 131_072).unwrap_or(false) {
                continue;
            }

            let Ok(content) = fs::read_to_string(&path) else {
                continue;
            };
            let class_name = path
                .file_stem()
                .and_then(|s| s.to_str())
                .unwrap_or("Application")
                .to_string();
            let full_class_name = match extract_java_package(&content) {
                Some(pkg) if !pkg.is_empty() => format!("{pkg}.{class_name}"),
                _ => class_name.clone(),
            };
            let file_rel_path = path
                .strip_prefix(module_dir)
                .ok()
                .map(|p| p.to_string_lossy().replace('\\', "/"))
                .unwrap_or_else(|| class_name.clone());

            if content.contains("@SpringBootApplication")
                || content.contains("SpringApplication.run(")
                || content.contains("runApplication<")
            {
                return Some(JavaEntryPoint {
                    class_name,
                    full_class_name,
                    file_rel_path,
                    is_spring_boot: true,
                });
            }

            if fallback_main.is_none()
                && (content.contains("public static void main(")
                    || content.contains("fun main(")
                    || content.contains("fun main()"))
            {
                fallback_main = Some(JavaEntryPoint {
                    class_name,
                    full_class_name,
                    file_rel_path,
                    is_spring_boot: false,
                });
            }
        }
    }

    fallback_main
}

/// Scans a user-selected directory for runnable Node.js, Maven multi-module, Gradle multi-project,
/// and executable JAR services. Never writes any files into the scanned directory.
pub fn scan_directory(raw_path: &Path) -> AppResult<ScanResult> {
    if !raw_path.exists() || !raw_path.is_dir() {
        return Err(AppError::BadRequest(crate::tf!(
            "目录不存在或无法访问：{}",
            "Directory does not exist or is not accessible: {}",
            raw_path.display()
        )));
    }

    let root = fs::canonicalize(raw_path).unwrap_or_else(|_| raw_path.to_path_buf());
    let root_display = display_path(&root);
    let suggested_project_name = root
        .file_name()
        .and_then(|s| s.to_str())
        .filter(|s| !s.trim().is_empty())
        .unwrap_or_else(|| crate::i18n::tr("本地项目", "Local Project"))
        .to_string();

    let mut candidates: Vec<ScannedServiceCandidate> = Vec::new();
    let mut warnings: Vec<String> = Vec::new();
    let mut visited_maven: HashSet<String> = HashSet::new();
    let mut visited_gradle: HashSet<String> = HashSet::new();
    let mut visited_node: HashSet<String> = HashSet::new();
    let mut visited_python: HashSet<String> = HashSet::new();
    let mut visited_jars: HashSet<String> = HashSet::new();

    // 1. Scan root directly
    if root.join("pom.xml").is_file() {
        scan_maven_root(
            &root,
            &mut candidates,
            &mut warnings,
            &mut visited_maven,
            &mut visited_jars,
        );
    }
    if root.join("settings.gradle").is_file()
        || root.join("settings.gradle.kts").is_file()
        || root.join("build.gradle").is_file()
        || root.join("build.gradle.kts").is_file()
    {
        scan_gradle_root(
            &root,
            &mut candidates,
            &mut warnings,
            &mut visited_gradle,
            &mut visited_jars,
        );
    }
    if root.join("package.json").is_file() || root.join("pnpm-workspace.yaml").is_file() {
        scan_node_workspace(&root, &root, &mut candidates, &mut visited_node);
    }
    if has_python_project_markers(&root) {
        scan_python_project(&root, &root, &mut candidates, &mut visited_python);
    }
    scan_jars_in_dir(&root, &root, false, &mut candidates, &mut visited_jars);

    // 2. Scan 1-level subdirectories (handles full-stack repos with e.g. `backend/` + `frontend/`,
    //    `web-ui/`, `apps/*`, `packages/*`, `services/*`, etc.)
    let mut visited_scan_dirs: HashSet<String> = HashSet::new();
    visited_scan_dirs.insert(normalize_path_key(&root));
    if let Ok(entries) = fs::read_dir(&root) {
        let mut subdirs: Vec<PathBuf> = entries
            .flatten()
            .map(|e| e.path())
            .filter(|p| p.is_dir() && !is_ignored_dir(p))
            .collect();
        subdirs.sort();

        for sub in subdirs {
            let key = normalize_path_key(&sub);
            if !visited_scan_dirs.insert(key.clone()) {
                continue;
            }
            if sub.join("pom.xml").is_file() && !visited_maven.contains(&key) {
                scan_maven_root(
                    &sub,
                    &mut candidates,
                    &mut warnings,
                    &mut visited_maven,
                    &mut visited_jars,
                );
            }
            if (sub.join("settings.gradle").is_file()
                || sub.join("settings.gradle.kts").is_file()
                || sub.join("build.gradle").is_file()
                || sub.join("build.gradle.kts").is_file())
                && !visited_gradle.contains(&key)
            {
                scan_gradle_root(
                    &sub,
                    &mut candidates,
                    &mut warnings,
                    &mut visited_gradle,
                    &mut visited_jars,
                );
            }
            if (sub.join("package.json").is_file() || sub.join("pnpm-workspace.yaml").is_file())
                && !visited_node.contains(&key)
            {
                scan_node_workspace(&sub, &root, &mut candidates, &mut visited_node);
            }
            if has_python_project_markers(&sub) && !visited_python.contains(&key) {
                scan_python_project(&sub, &root, &mut candidates, &mut visited_python);
            }
            if let Some(name) = sub.file_name().and_then(|n| n.to_str()) {
                if matches!(
                    name.to_ascii_lowercase().as_str(),
                    "apps"
                        | "packages"
                        | "web"
                        | "clients"
                        | "frontend"
                        | "ui"
                        | "services"
                        | "backend"
                        | "agents"
                ) {
                    if let Ok(inner) = fs::read_dir(&sub) {
                        let mut inner_dirs: Vec<PathBuf> = inner
                            .flatten()
                            .map(|e| e.path())
                            .filter(|p| p.is_dir() && !is_ignored_dir(p))
                            .collect();
                        inner_dirs.sort();
                        for child in inner_dirs {
                            let child_key = normalize_path_key(&child);
                            if !visited_scan_dirs.insert(child_key.clone()) {
                                continue;
                            }
                            if child.join("package.json").is_file()
                                && !visited_node.contains(&child_key)
                            {
                                scan_node_package(
                                    &child,
                                    &root,
                                    &mut candidates,
                                    &mut visited_node,
                                );
                            }
                            if has_python_project_markers(&child)
                                && !visited_python.contains(&child_key)
                            {
                                scan_python_project(
                                    &child,
                                    &root,
                                    &mut candidates,
                                    &mut visited_python,
                                );
                            }
                        }
                    }
                }
            }
        }
    }

    // Sort recommended candidates first, then by kind & name
    candidates.sort_by(|a, b| {
        b.recommended
            .cmp(&a.recommended)
            .then_with(|| a.kind.cmp(&b.kind))
            .then_with(|| a.name.cmp(&b.name))
    });

    Ok(ScanResult {
        suggested_project_name,
        root_dir: root_display,
        candidates,
        warnings,
    })
}

// -----------------------------------------------------------------------------
// Spring Config, Real Service Name & Port Extraction
// -----------------------------------------------------------------------------

#[derive(Debug, Clone, Default)]
pub(crate) struct SpringAppMeta {
    pub app_name: Option<String>,
    pub server_port: Option<u16>,
    pub context_path: Option<String>,
    pub active_profiles: Vec<String>,
    pub config_files: Vec<String>,
}

fn strip_yaml_inline_comment(line: &str) -> &str {
    let mut in_single = false;
    let mut in_double = false;
    let bytes = line.as_bytes();
    for (i, &b) in bytes.iter().enumerate() {
        match b {
            b'\'' if !in_double => in_single = !in_single,
            b'"' if !in_single => in_double = !in_double,
            b'#' if !in_single && !in_double && (i == 0 || bytes[i - 1].is_ascii_whitespace()) => {
                return &line[..i];
            }
            _ => {}
        }
    }
    line
}

/// Resolves Spring `${VAR:default}` placeholders to their literal default value,
/// returning `None` for unresolved placeholders like `${APP_NAME}` or `@artifactId@`.
pub(crate) fn clean_config_scalar(raw: &str) -> Option<String> {
    let mut v = raw.trim().trim_matches(['"', '\'']).trim().to_string();
    if v.is_empty() {
        return None;
    }
    if v.starts_with("${") && v.ends_with('}') && v.len() > 3 {
        let inner = &v[2..v.len() - 1];
        if let Some((_, def)) = inner.split_once(':') {
            v = def.trim().trim_matches(['"', '\'']).trim().to_string();
        } else {
            return None;
        }
    }
    if v.is_empty() || v.contains("${") || (v.starts_with('@') && v.ends_with('@')) {
        return None;
    }
    Some(v)
}

/// Indentation-aware YAML path lookup supporting nested blocks, dotted keys, and multi-document YAML.
pub(crate) fn extract_yaml_value(content: &str, target_path: &[&str]) -> Option<String> {
    let mut stack: Vec<(usize, String)> = Vec::new();

    for raw_line in content.lines() {
        let stripped = strip_yaml_inline_comment(raw_line);
        let trimmed = stripped.trim();
        if trimmed.is_empty() {
            continue;
        }
        if trimmed == "---" || trimmed == "..." {
            stack.clear();
            continue;
        }
        if trimmed.starts_with('-') {
            continue;
        }
        let Some((raw_key, raw_val)) = trimmed.split_once(':') else {
            continue;
        };
        let key_str = raw_key.trim().trim_matches(['"', '\'']);
        if key_str.is_empty() {
            continue;
        }
        let indent = stripped
            .chars()
            .take_while(|c| *c == ' ' || *c == '\t')
            .map(|c| if c == '\t' { 2 } else { 1 })
            .sum::<usize>();

        while let Some((top_indent, _)) = stack.last() {
            if *top_indent >= indent {
                stack.pop();
            } else {
                break;
            }
        }

        let key_parts: Vec<String> = key_str
            .split('.')
            .map(|s| s.trim().to_string())
            .filter(|s| !s.is_empty())
            .collect();
        if key_parts.is_empty() {
            continue;
        }

        let val_str = raw_val.trim();
        if val_str.is_empty() {
            for (idx, part) in key_parts.into_iter().enumerate() {
                stack.push((indent + idx, part));
            }
            continue;
        }

        let mut full_path: Vec<&str> = stack.iter().map(|(_, k)| k.as_str()).collect();
        for part in &key_parts {
            full_path.push(part.as_str());
        }
        if full_path.len() == target_path.len()
            && full_path
                .iter()
                .zip(target_path.iter())
                .all(|(a, b)| a.eq_ignore_ascii_case(b))
        {
            if let Some(clean) = clean_config_scalar(val_str) {
                return Some(clean);
            }
        }
    }
    None
}

fn extract_properties_value(content: &str, key: &str) -> Option<String> {
    for raw_line in content.lines() {
        let trimmed = raw_line.trim();
        if trimmed.is_empty() || trimmed.starts_with('#') || trimmed.starts_with('!') {
            continue;
        }
        let split = trimmed.split_once('=').or_else(|| trimmed.split_once(':'));
        let Some((k, v)) = split else {
            continue;
        };
        if k.trim().eq_ignore_ascii_case(key) {
            if let Some(clean) = clean_config_scalar(v) {
                return Some(clean);
            }
        }
    }
    None
}

fn read_spring_kv(content: &str, is_yaml: bool, path: &[&str]) -> Option<String> {
    if is_yaml {
        extract_yaml_value(content, path)
    } else {
        let joined = path.join(".");
        extract_properties_value(content, &joined)
    }
}

pub(crate) fn inspect_spring_config(module_dir: &Path) -> SpringAppMeta {
    let mut meta = SpringAppMeta::default();
    let candidate_dirs = [
        module_dir.join("src").join("main").join("resources"),
        module_dir
            .join("src")
            .join("main")
            .join("resources")
            .join("config"),
        module_dir.join("config"),
    ];

    let base_names = [
        "bootstrap.yml",
        "bootstrap.yaml",
        "bootstrap.properties",
        "application.yml",
        "application.yaml",
        "application.properties",
    ];
    let mut files_to_read: Vec<PathBuf> = Vec::new();
    let mut seen_files: HashSet<String> = HashSet::new();

    for dir in &candidate_dirs {
        if !dir.is_dir() {
            continue;
        }
        for fname in &base_names {
            let p = dir.join(fname);
            if p.is_file() && seen_files.insert(normalize_path_key(&p)) {
                files_to_read.push(p);
            }
        }
    }

    // First pass over base configs to discover active profiles
    let mut profile_names: Vec<String> = vec!["dev".into(), "local".into()];
    for p in &files_to_read {
        let Ok(content) = fs::read_to_string(p) else {
            continue;
        };
        let is_yaml = p
            .extension()
            .and_then(|e| e.to_str())
            .map(|e| e.eq_ignore_ascii_case("yml") || e.eq_ignore_ascii_case("yaml"))
            .unwrap_or(false);
        if let Some(active) = read_spring_kv(&content, is_yaml, &["spring", "profiles", "active"]) {
            for prof in active.split(',').map(str::trim).filter(|s| !s.is_empty()) {
                if !meta
                    .active_profiles
                    .iter()
                    .any(|x| x.eq_ignore_ascii_case(prof))
                {
                    meta.active_profiles.push(prof.to_string());
                }
                if !profile_names.iter().any(|x| x.eq_ignore_ascii_case(prof)) {
                    profile_names.insert(0, prof.to_string());
                }
            }
        }
    }

    // Append profile-specific configs (active profile first, then dev/local)
    for dir in &candidate_dirs {
        if !dir.is_dir() {
            continue;
        }
        for prof in &profile_names {
            for ext in ["yml", "yaml", "properties"] {
                for prefix in ["bootstrap", "application"] {
                    let p = dir.join(format!("{prefix}-{prof}.{ext}"));
                    if p.is_file() && seen_files.insert(normalize_path_key(&p)) {
                        files_to_read.push(p);
                    }
                }
            }
        }
    }

    for p in files_to_read {
        let rel = p
            .strip_prefix(module_dir)
            .ok()
            .map(|r| r.to_string_lossy().replace('\\', "/"))
            .unwrap_or_else(|| display_path(&p));
        meta.config_files.push(rel);

        let Ok(content) = fs::read_to_string(&p) else {
            continue;
        };
        let is_yaml = p
            .extension()
            .and_then(|e| e.to_str())
            .map(|e| e.eq_ignore_ascii_case("yml") || e.eq_ignore_ascii_case("yaml"))
            .unwrap_or(false);

        if meta.app_name.is_none() {
            if let Some(name) =
                read_spring_kv(&content, is_yaml, &["spring", "application", "name"])
            {
                meta.app_name = Some(name);
            }
        }
        if meta.server_port.is_none() {
            if let Some(port_str) = read_spring_kv(&content, is_yaml, &["server", "port"]) {
                if let Ok(port) = port_str.parse::<u16>() {
                    if port > 0 {
                        meta.server_port = Some(port);
                    }
                }
            }
        }
        if meta.context_path.is_none() {
            if let Some(ctx) =
                read_spring_kv(&content, is_yaml, &["server", "servlet", "context-path"])
                    .or_else(|| read_spring_kv(&content, is_yaml, &["server", "context-path"]))
            {
                if ctx != "/" {
                    meta.context_path = Some(ctx);
                }
            }
        }
    }

    meta
}

fn detect_spring_port(module_dir: &Path) -> Option<u16> {
    inspect_spring_config(module_dir).server_port
}

pub(crate) fn is_generic_module_name(name: &str) -> bool {
    matches!(
        name.trim().to_ascii_lowercase().as_str(),
        "start"
            | "starter"
            | "bootstrap"
            | "boot"
            | "launcher"
            | "server"
            | "app"
            | "application"
            | "main"
            | "entry"
            | "runner"
            | "runtime"
            | "backend"
            | "service"
            | "web"
            | "api"
            | "dist"
            | "core"
    )
}

fn pascal_to_kebab(input: &str) -> String {
    let mut out = String::new();
    let chars: Vec<char> = input.chars().collect();
    for (i, &c) in chars.iter().enumerate() {
        if c.is_ascii_uppercase() {
            if i > 0 {
                let prev = chars[i - 1];
                let next_lower = chars
                    .get(i + 1)
                    .map(|n| n.is_ascii_lowercase())
                    .unwrap_or(false);
                if prev.is_ascii_lowercase()
                    || prev.is_ascii_digit()
                    || (prev.is_ascii_uppercase() && next_lower)
                {
                    out.push('-');
                }
            }
            out.push(c.to_ascii_lowercase());
        } else if c == '_' {
            out.push('-');
        } else {
            out.push(c);
        }
    }
    out.trim_matches('-').to_string()
}

fn extract_main_class_service_stem(class_name: &str) -> Option<String> {
    let mut stem = class_name.trim().to_string();
    for suffix in [
        "SpringBootApplication",
        "BootApplication",
        "Application",
        "Starter",
        "Bootstrap",
        "Launcher",
        "App",
        "Main",
    ] {
        if let Some(stripped) = stem.strip_suffix(suffix) {
            if !stripped.is_empty() {
                stem = stripped.to_string();
                break;
            }
        }
    }
    let kebab = pascal_to_kebab(&stem);
    if kebab.len() < 2 || is_generic_module_name(&kebab) || kebab == "spring-boot" {
        return None;
    }
    Some(kebab)
}

pub(crate) fn extract_common_module_prefix(module_names: &[String]) -> Option<String> {
    let mut counts: std::collections::HashMap<String, usize> = std::collections::HashMap::new();
    for raw in module_names {
        let leaf = raw.rsplit([':', '/']).next().unwrap_or(raw).trim();
        if leaf.is_empty() || is_generic_module_name(leaf) {
            continue;
        }
        if let Some((prefix, _rest)) = leaf.split_once('-') {
            let p = prefix.trim().to_ascii_lowercase();
            if p.len() >= 2 && !is_generic_module_name(&p) && p != "spring" && p != "common" {
                *counts.entry(p).or_insert(0) += 1;
            }
        }
    }
    counts
        .into_iter()
        .filter(|(_, count)| *count >= 2)
        .max_by_key(|(_, count)| *count)
        .map(|(prefix, _)| prefix)
}

fn clean_parent_project_name(raw: &str) -> Option<String> {
    let mut s = raw.trim().to_string();
    for suffix in ["-parent", "-root", "-aggregator", "-bom", "-all"] {
        if let Some(stripped) = s.strip_suffix(suffix) {
            if !stripped.is_empty() {
                s = stripped.to_string();
                break;
            }
        }
    }
    if s.is_empty() || is_generic_module_name(&s) {
        None
    } else {
        Some(s)
    }
}

/// Resolves the most faithful real backend service name for a runnable Java module.
/// Returns `(resolved_name, source_label)`.
#[allow(clippy::too_many_arguments)]
pub(crate) fn resolve_real_java_service_name(
    raw_module_name: &str,
    spring_meta: &SpringAppMeta,
    archive_or_final_name: Option<&str>,
    entry: Option<&JavaEntryPoint>,
    root_project_name: Option<&str>,
    backend_root_dir_name: Option<&str>,
    sibling_module_names: &[String],
) -> (String, &'static str) {
    // 1. Authoritative `spring.application.name`
    if let Some(app_name) = spring_meta.app_name.as_deref() {
        let trimmed = app_name.trim();
        if !trimmed.is_empty() && !is_generic_module_name(trimmed) {
            return (trimmed.to_string(), "spring.application.name");
        }
    }

    // 2. Explicit `bootJar.archiveBaseName` / Maven `<finalName>`
    if let Some(arch) = archive_or_final_name.and_then(clean_config_scalar) {
        if !is_generic_module_name(&arch) {
            return (arch, crate::i18n::tr("构建产物名", "artifact name"));
        }
    }

    // 3. Non-generic module name / artifactId (e.g. `mall-gateway`, `user-service`, `order-start`)
    let raw_trimmed = raw_module_name.trim();
    if !raw_trimmed.is_empty() && !is_generic_module_name(raw_trimmed) {
        return (
            raw_trimmed.to_string(),
            crate::i18n::tr("模块名", "module name"),
        );
    }

    // 4. Module name is generic (e.g. `start`, `bootstrap`, `launcher`, `server`):
    //    infer the real service identity from main class, sibling DDD prefix, or project root.
    if let Some(ep) = entry {
        if let Some(stem) = extract_main_class_service_stem(&ep.class_name) {
            return (stem, crate::i18n::tr("启动类名称", "main class"));
        }
    }

    let cleaned_root = root_project_name.and_then(clean_parent_project_name);
    if let Some(prefix) = extract_common_module_prefix(sibling_module_names) {
        // If rootProject.name explicitly contains the prefix (e.g. `order-backend` / `acme-order`), prefer it.
        if let Some(ref rp) = cleaned_root {
            if rp.to_ascii_lowercase().contains(&prefix) {
                return (rp.clone(), "rootProject.name");
            }
        }
        return (
            format!("{prefix}-service"),
            crate::i18n::tr("多模块前缀", "module prefix"),
        );
    }

    if let Some(rp) = cleaned_root {
        return (rp, crate::i18n::tr("项目构建名", "project build name"));
    }

    if let Some(dir_name) = backend_root_dir_name.and_then(clean_parent_project_name) {
        return (dir_name, crate::i18n::tr("项目目录", "project directory"));
    }

    (
        raw_trimmed.to_string(),
        crate::i18n::tr("模块目录", "module directory"),
    )
}

// -----------------------------------------------------------------------------
// Maven Scanner (single module + up to 2-level nested aggregators)
// -----------------------------------------------------------------------------

#[derive(Debug, Default)]
pub(crate) struct ParsedPom {
    pub artifact_id: Option<String>,
    pub final_name: Option<String>,
    pub packaging: Option<String>,
    pub modules: Vec<String>,
    pub dependency_artifact_ids: Vec<String>,
    pub has_spring_boot_plugin_active: bool,
}

fn strip_xml_comments(xml: &str) -> String {
    static RE_COMMENT: OnceLock<Regex> = OnceLock::new();
    let re = RE_COMMENT.get_or_init(|| Regex::new(r"(?s)<!--.*?-->").unwrap());
    re.replace_all(xml, "").into_owned()
}

fn strip_xml_block(xml: &str, tag: &str) -> String {
    let pattern = format!(r"(?s)<{tag}\b[^>]*>.*?</{tag}>");
    if let Ok(re) = Regex::new(&pattern) {
        re.replace_all(xml, "").into_owned()
    } else {
        xml.to_string()
    }
}

fn extract_first_tag(xml: &str, tag: &str) -> Option<String> {
    let pattern = format!(r"(?s)<{tag}\b[^>]*>\s*([^<]+?)\s*</{tag}>");
    let re = Regex::new(&pattern).ok()?;
    re.captures(xml).map(|c| c[1].trim().to_string())
}

fn has_active_spring_boot_maven_plugin(clean_xml: &str) -> bool {
    static RE_PLUGIN: OnceLock<Regex> = OnceLock::new();
    let re = RE_PLUGIN.get_or_init(|| {
        Regex::new(r"(?s)<plugin\b[^>]*>.*?spring-boot-maven-plugin.*?</plugin>").unwrap()
    });
    for m in re.find_iter(clean_xml) {
        let block = m.as_str();
        if !block.contains("<skip>true</skip>") {
            return true;
        }
    }
    false
}

pub(crate) fn parse_pom_xml(content: &str) -> ParsedPom {
    let clean = strip_xml_comments(content);

    static RE_MODULES_BLOCK: OnceLock<Regex> = OnceLock::new();
    static RE_MODULE_ITEM: OnceLock<Regex> = OnceLock::new();
    static RE_DEP_BLOCK: OnceLock<Regex> = OnceLock::new();
    static RE_DEP_ITEM: OnceLock<Regex> = OnceLock::new();
    let re_block =
        RE_MODULES_BLOCK.get_or_init(|| Regex::new(r"(?s)<modules>(.*?)</modules>").unwrap());
    let re_item =
        RE_MODULE_ITEM.get_or_init(|| Regex::new(r"(?s)<module>\s*([^<]+?)\s*</module>").unwrap());
    let re_deps =
        RE_DEP_BLOCK.get_or_init(|| Regex::new(r"(?s)<dependencies>(.*?)</dependencies>").unwrap());
    let re_dep_art = RE_DEP_ITEM.get_or_init(|| {
        Regex::new(
            r"(?s)<dependency\b[^>]*>.*?<artifactId>\s*([^<]+?)\s*</artifactId>.*?</dependency>",
        )
        .unwrap()
    });

    let mut modules = Vec::new();
    let mut seen_mod = HashSet::new();
    for block_cap in re_block.captures_iter(&clean) {
        for item_cap in re_item.captures_iter(&block_cap[1]) {
            let m = item_cap[1].trim().replace('\\', "/");
            if !m.is_empty() && seen_mod.insert(m.clone()) {
                modules.push(m);
            }
        }
    }

    let without_dep_mgmt = strip_xml_block(&clean, "dependencyManagement");
    let mut dependency_artifact_ids = Vec::new();
    let mut seen_dep = HashSet::new();
    for block_cap in re_deps.captures_iter(&without_dep_mgmt) {
        for dep_cap in re_dep_art.captures_iter(&block_cap[1]) {
            let art = dep_cap[1].trim().to_string();
            if !art.is_empty() && seen_dep.insert(art.clone()) {
                dependency_artifact_ids.push(art);
            }
        }
    }

    let final_name = extract_first_tag(&clean, "finalName").and_then(|v| clean_config_scalar(&v));
    let has_spring_boot_plugin_active = has_active_spring_boot_maven_plugin(&clean);

    let mut top = clean;
    for tag in [
        "parent",
        "dependencies",
        "dependencyManagement",
        "build",
        "profiles",
        "reporting",
        "repositories",
        "pluginRepositories",
        "modules",
    ] {
        top = strip_xml_block(&top, tag);
    }

    ParsedPom {
        artifact_id: extract_first_tag(&top, "artifactId"),
        final_name,
        packaging: extract_first_tag(&top, "packaging"),
        modules,
        dependency_artifact_ids,
        has_spring_boot_plugin_active,
    }
}

fn maven_wrapper_cmd(root: &Path) -> (&'static str, bool) {
    #[cfg(windows)]
    {
        if root.join("mvnw.cmd").is_file() {
            return ("mvnw.cmd", true);
        }
        ("mvn", false)
    }
    #[cfg(not(windows))]
    {
        if root.join("mvnw").is_file() {
            return ("./mvnw", true);
        }
        ("mvn", false)
    }
}

fn scan_maven_root(
    maven_root: &Path,
    candidates: &mut Vec<ScannedServiceCandidate>,
    warnings: &mut Vec<String>,
    visited: &mut HashSet<String>,
    visited_jars: &mut HashSet<String>,
) {
    let root_key = normalize_path_key(maven_root);
    if !visited.insert(root_key) {
        return;
    }

    let Ok(root_xml) = fs::read_to_string(maven_root.join("pom.xml")) else {
        return;
    };
    let root_pom = parse_pom_xml(&root_xml);
    let (mvn_cmd, has_wrapper) = maven_wrapper_cmd(maven_root);
    let root_str = display_path(maven_root);

    if !has_wrapper {
        warnings.push(crate::tf!(
            "Maven 目录 {} 未包含 mvnw，将使用 `mvn`（如未加入系统 PATH，请在「工具链」登记 Maven 目录）",
            "Maven directory {} has no mvnw wrapper; `mvn` will be used (register Maven in Toolchains if not on PATH)",
            root_str
        ));
    }

    if root_pom.modules.is_empty() {
        let packaging = root_pom.packaging.as_deref().unwrap_or("jar");
        let entry = find_java_main_entry(maven_root);
        let spring_meta = inspect_spring_config(maven_root);
        let has_cfg = !spring_meta.config_files.is_empty();
        let is_runnable = entry.as_ref().map(|e| e.is_spring_boot).unwrap_or(false)
            || (root_pom.has_spring_boot_plugin_active && (entry.is_some() || has_cfg))
            || (packaging != "pom" && has_cfg && entry.is_some());

        if packaging != "pom" || is_runnable {
            let raw_name = root_pom.artifact_id.as_deref().unwrap_or_else(|| {
                maven_root
                    .file_name()
                    .and_then(|s| s.to_str())
                    .unwrap_or("maven-app")
            });
            let dir_name = maven_root.file_name().and_then(|s| s.to_str());
            let (name, _) = if is_runnable {
                resolve_real_java_service_name(
                    raw_name,
                    &spring_meta,
                    root_pom.final_name.as_deref(),
                    entry.as_ref(),
                    root_pom.artifact_id.as_deref(),
                    dir_name,
                    &[],
                )
            } else {
                (
                    raw_name.to_string(),
                    crate::i18n::tr("模块目录", "module directory"),
                )
            };
            let port = spring_meta.server_port;
            let desc = if let Some(ref ep) = entry {
                crate::tf!(
                    "Maven 可启动服务 · {}",
                    "Maven runnable service · {}",
                    ep.class_name
                )
            } else if root_pom.has_spring_boot_plugin_active {
                crate::i18n::tr("Maven Spring Boot 服务", "Maven Spring Boot service").into()
            } else {
                crate::i18n::tr(
                    "Maven 单模块项目（未检测到启动类）",
                    "Maven single-module project (no entrypoint detected)",
                )
                .into()
            };
            candidates.push(ScannedServiceCandidate {
                name,
                kind: "java_maven".into(),
                root_dir: root_str.clone(),
                working_dir: root_str,
                module_name: String::new(),
                command: format!("{mvn_cmd} spring-boot:run"),
                pre_command: format!("{mvn_cmd} compile -DskipTests"),
                expected_port: port,
                description: desc,
                recommended: is_runnable,
            });
        }
        scan_jars_in_dir(maven_root, maven_root, false, candidates, visited_jars);
        return;
    }

    // Collect up to 2 levels of nested aggregator modules
    let mut leaf_modules: Vec<(String, PathBuf, ParsedPom)> = Vec::new();
    for m1 in &root_pom.modules {
        let dir1 = maven_root.join(m1);
        if !dir1.is_dir() || !visited.insert(normalize_path_key(&dir1)) {
            continue;
        }
        let Ok(xml1) = fs::read_to_string(dir1.join("pom.xml")) else {
            continue;
        };
        let pom1 = parse_pom_xml(&xml1);
        if !pom1.modules.is_empty() {
            for m2 in &pom1.modules {
                let dir2 = dir1.join(m2);
                if !dir2.is_dir() || !visited.insert(normalize_path_key(&dir2)) {
                    continue;
                }
                let Ok(xml2) = fs::read_to_string(dir2.join("pom.xml")) else {
                    continue;
                };
                let pom2 = parse_pom_xml(&xml2);
                let rel = format!(
                    "{}/{}",
                    m1.trim_end_matches('/'),
                    m2.trim_start_matches('/')
                );
                leaf_modules.push((rel, dir2, pom2));
            }
        } else {
            leaf_modules.push((m1.clone(), dir1, pom1));
        }
    }

    let sibling_names: Vec<String> = leaf_modules
        .iter()
        .map(|(rel, dir, pom)| {
            pom.artifact_id.clone().unwrap_or_else(|| {
                dir.file_name()
                    .and_then(|s| s.to_str())
                    .unwrap_or(rel)
                    .to_string()
            })
        })
        .collect();
    let dir_name = maven_root.file_name().and_then(|s| s.to_str());

    for (rel_path, mod_dir, pom) in leaf_modules {
        let packaging = pom.packaging.as_deref().unwrap_or("jar");
        let entry = find_java_main_entry(&mod_dir);
        let spring_meta = inspect_spring_config(&mod_dir);
        let has_cfg = !spring_meta.config_files.is_empty();
        let is_boot_entry = entry.as_ref().map(|e| e.is_spring_boot).unwrap_or(false);
        let is_runnable =
            is_boot_entry || (pom.has_spring_boot_plugin_active && (entry.is_some() || has_cfg));

        if packaging == "pom" && !is_runnable {
            continue;
        }
        let raw_name = pom.artifact_id.clone().unwrap_or_else(|| {
            mod_dir
                .file_name()
                .and_then(|s| s.to_str())
                .unwrap_or(&rel_path)
                .to_string()
        });
        let (name, name_src) = if is_runnable {
            resolve_real_java_service_name(
                &raw_name,
                &spring_meta,
                pom.final_name.as_deref(),
                entry.as_ref(),
                root_pom.artifact_id.as_deref(),
                dir_name,
                &sibling_names,
            )
        } else {
            (
                raw_name.clone(),
                crate::i18n::tr("模块目录", "module directory"),
            )
        };
        let port = spring_meta.server_port;
        let desc = if let Some(ref ep) = entry {
            let src_note = if name != raw_name {
                crate::tf!(" · 识别自 {name_src}", " · from {name_src}")
            } else {
                String::new()
            };
            if ep.is_spring_boot {
                crate::tf!(
                    "Maven Spring Boot 启动模块 · {} ({rel_path}{src_note})",
                    "Maven Spring Boot entrypoint · {} ({rel_path}{src_note})",
                    ep.class_name
                )
            } else {
                crate::tf!(
                    "Maven 可执行模块 · {} ({rel_path}{src_note})",
                    "Maven runnable module · {} ({rel_path}{src_note})",
                    ep.class_name
                )
            }
        } else if pom.has_spring_boot_plugin_active && has_cfg {
            crate::tf!(
                "Maven Spring Boot 模块 ({rel_path})",
                "Maven Spring Boot module ({rel_path})"
            )
        } else {
            crate::tf!(
                "Maven 库/分层模块（无启动类 · {rel_path}）",
                "Maven library module (no entrypoint · {rel_path})"
            )
        };

        let pl_arg = if rel_path.chars().any(char::is_whitespace) {
            format!("\"{rel_path}\"")
        } else {
            rel_path.clone()
        };
        candidates.push(ScannedServiceCandidate {
            name,
            kind: "java_maven".into(),
            root_dir: root_str.clone(),
            working_dir: root_str.clone(),
            module_name: rel_path.clone(),
            command: format!("{mvn_cmd} -pl {pl_arg} spring-boot:run"),
            pre_command: format!("{mvn_cmd} -pl {pl_arg} -am install -DskipTests"),
            expected_port: port,
            description: desc,
            recommended: is_runnable,
        });

        scan_jars_in_dir(&mod_dir, maven_root, false, candidates, visited_jars);
    }
}

// -----------------------------------------------------------------------------
// Gradle Scanner (strict plugin + @SpringBootApplication entry-point verification)
// -----------------------------------------------------------------------------

fn gradle_wrapper_cmd(root: &Path) -> (&'static str, bool) {
    #[cfg(windows)]
    {
        if root.join("gradlew.bat").is_file() {
            return ("gradlew.bat", true);
        }
        ("gradle", false)
    }
    #[cfg(not(windows))]
    {
        if root.join("gradlew").is_file() {
            return ("./gradlew", true);
        }
        ("gradle", false)
    }
}

pub(crate) fn strip_gradle_comments(content: &str) -> String {
    static RE_BLOCK: OnceLock<Regex> = OnceLock::new();
    static RE_LINE: OnceLock<Regex> = OnceLock::new();
    let no_block = RE_BLOCK
        .get_or_init(|| Regex::new(r"(?s)/\*.*?\*/").unwrap())
        .replace_all(content, "");
    RE_LINE
        .get_or_init(|| Regex::new(r"(?m)//.*$").unwrap())
        .replace_all(&no_block, "")
        .into_owned()
}

pub(crate) fn parse_gradle_root_project_name(content: &str) -> Option<String> {
    let clean = strip_gradle_comments(content);
    static RE_ROOT: OnceLock<Regex> = OnceLock::new();
    let re = RE_ROOT
        .get_or_init(|| Regex::new(r#"rootProject\s*\.\s*name\s*=\s*['"]([^'"]+)['"]"#).unwrap());
    re.captures(&clean)
        .map(|c| c[1].trim().to_string())
        .filter(|s| !s.is_empty())
}

pub(crate) fn parse_gradle_archive_base_name(clean_build: &str) -> Option<String> {
    static RE_ARCH: OnceLock<Regex> = OnceLock::new();
    let re = RE_ARCH.get_or_init(|| {
        Regex::new(
            r#"(?:archiveBaseName\s*(?:\.set\s*\(|=)\s*['"]([^'"]+)['"]|archivesBaseName\s*=\s*['"]([^'"]+)['"])"#,
        )
        .unwrap()
    });
    re.captures(clean_build)
        .and_then(|c| c.get(1).or_else(|| c.get(2)))
        .map(|m| m.as_str().trim().to_string())
        .filter(|s| !s.is_empty())
}

pub(crate) fn parse_gradle_project_dirs(
    content: &str,
) -> std::collections::HashMap<String, String> {
    let clean = strip_gradle_comments(content);
    static RE_PDIR: OnceLock<Regex> = OnceLock::new();
    let re = RE_PDIR.get_or_init(|| {
        Regex::new(
            r#"project\s*\(\s*['"]([^'"]+)['"]\s*\)\s*\.\s*projectDir\s*=\s*(?:new\s+File|file)\s*\(\s*['"]([^'"]+)['"]"#,
        )
        .unwrap()
    });
    let mut map = std::collections::HashMap::new();
    for cap in re.captures_iter(&clean) {
        let raw_mod = cap[1].trim();
        let norm = if raw_mod.starts_with(':') {
            raw_mod.to_string()
        } else {
            format!(":{raw_mod}")
        };
        map.insert(norm, cap[2].trim().replace('\\', "/"));
    }
    map
}

pub(crate) fn gradle_has_boot_plugin(clean_build: &str) -> bool {
    static RE_PLUGIN: OnceLock<Regex> = OnceLock::new();
    let re = RE_PLUGIN.get_or_init(|| {
        Regex::new(
            r#"(?:id\s*\(?\s*['"]org\.springframework\.boot['"]|apply\s+plugin\s*:\s*['"]org\.springframework\.boot['"]|alias\s*\([^)]*spring[^)]*boot)"#,
        )
        .unwrap()
    });
    re.is_match(clean_build)
}

pub(crate) fn gradle_boot_jar_disabled(clean_build: &str) -> bool {
    static RE_DISABLED: OnceLock<Regex> = OnceLock::new();
    let re = RE_DISABLED.get_or_init(|| {
        Regex::new(
            r#"(?s)(?:bootJar\s*\{[^}]*enabled\s*=\s*false|bootJar\.enabled\s*=\s*false|tasks\.named\s*\(\s*['"]bootJar['"]\s*\)[^{]*\{[^}]*enabled\s*=\s*false)"#,
        )
        .unwrap()
    });
    re.is_match(clean_build)
}

pub(crate) fn gradle_has_application_plugin(clean_build: &str) -> bool {
    static RE_APP: OnceLock<Regex> = OnceLock::new();
    let re = RE_APP.get_or_init(|| {
        Regex::new(
            r#"(?:id\s*\(?\s*['"]application['"]|apply\s+plugin\s*:\s*['"]application['"]|\bapplication\s*\{)"#,
        )
        .unwrap()
    });
    re.is_match(clean_build)
}

pub(crate) fn parse_gradle_includes(content: &str) -> Vec<String> {
    let clean = strip_gradle_comments(content);

    static RE_INCLUDE: OnceLock<Regex> = OnceLock::new();
    static RE_QUOTED: OnceLock<Regex> = OnceLock::new();
    let re_inc = RE_INCLUDE
        .get_or_init(|| Regex::new(r#"(?s)\binclude\s*(?:\(([^)]*)\)|([^\r\n;]+))"#).unwrap());
    let re_str = RE_QUOTED.get_or_init(|| Regex::new(r#"['"]([^'"]+)['"]"#).unwrap());

    let mut modules = Vec::new();
    let mut seen = HashSet::new();
    for cap in re_inc.captures_iter(&clean) {
        let arg_text = cap
            .get(1)
            .or_else(|| cap.get(2))
            .map(|m| m.as_str())
            .unwrap_or("");
        for q in re_str.captures_iter(arg_text) {
            let raw = q[1].trim();
            if raw.is_empty() {
                continue;
            }
            let normalized = if raw.starts_with(':') {
                raw.to_string()
            } else {
                format!(":{raw}")
            };
            if seen.insert(normalized.clone()) {
                modules.push(normalized);
            }
        }
    }
    modules
}

pub(crate) fn read_gradle_build_file(dir: &Path) -> Option<String> {
    for fname in ["build.gradle.kts", "build.gradle"] {
        let p = dir.join(fname);
        if p.is_file() {
            if let Ok(content) = fs::read_to_string(&p) {
                return Some(content);
            }
        }
    }
    None
}

fn scan_gradle_root(
    gradle_root: &Path,
    candidates: &mut Vec<ScannedServiceCandidate>,
    warnings: &mut Vec<String>,
    visited: &mut HashSet<String>,
    visited_jars: &mut HashSet<String>,
) {
    let root_key = normalize_path_key(gradle_root);
    if !visited.insert(root_key) {
        return;
    }

    let (gradle_cmd, has_wrapper) = gradle_wrapper_cmd(gradle_root);
    let root_str = display_path(gradle_root);

    if !has_wrapper {
        warnings.push(crate::tf!(
            "Gradle 目录 {} 未包含 gradlew，将使用 `gradle`（如未加入系统 PATH，请在「工具链」登记 Gradle 目录）",
            "Gradle directory {} has no gradlew wrapper; `gradle` will be used (register Gradle in Toolchains if not on PATH)",
            root_str
        ));
    }

    let settings_content = fs::read_to_string(gradle_root.join("settings.gradle.kts"))
        .or_else(|_| fs::read_to_string(gradle_root.join("settings.gradle")))
        .ok();
    let root_project_name = settings_content
        .as_deref()
        .and_then(parse_gradle_root_project_name);
    let custom_dirs = settings_content
        .as_deref()
        .map(parse_gradle_project_dirs)
        .unwrap_or_default();
    let includes = settings_content
        .as_deref()
        .map(parse_gradle_includes)
        .unwrap_or_default();
    let dir_name = gradle_root.file_name().and_then(|s| s.to_str());

    if includes.is_empty() {
        if let Some(build_txt) = read_gradle_build_file(gradle_root) {
            let clean = strip_gradle_comments(&build_txt);
            let entry = find_java_main_entry(gradle_root);
            let spring_meta = inspect_spring_config(gradle_root);
            let has_boot = gradle_has_boot_plugin(&clean) && !gradle_boot_jar_disabled(&clean);
            let has_app = gradle_has_application_plugin(&clean);
            let has_cfg = !spring_meta.config_files.is_empty();
            let is_boot = entry.as_ref().map(|e| e.is_spring_boot).unwrap_or(false)
                || (has_boot && (entry.is_some() || has_cfg));
            let is_runnable = is_boot || (has_app && entry.is_some());

            if is_runnable || has_boot || has_app {
                let raw_name = root_project_name
                    .as_deref()
                    .or(dir_name)
                    .unwrap_or("gradle-app");
                let archive_name = parse_gradle_archive_base_name(&clean);
                let (name, _) = if is_runnable {
                    resolve_real_java_service_name(
                        raw_name,
                        &spring_meta,
                        archive_name.as_deref(),
                        entry.as_ref(),
                        root_project_name.as_deref(),
                        dir_name,
                        &[],
                    )
                } else {
                    (
                        raw_name.to_string(),
                        crate::i18n::tr("项目目录", "project directory"),
                    )
                };
                let task = if is_boot || has_boot {
                    "bootRun"
                } else {
                    "run"
                };
                let desc = if let Some(ref ep) = entry {
                    crate::tf!(
                        "Gradle 可启动服务 · {}",
                        "Gradle runnable service · {}",
                        ep.class_name
                    )
                } else {
                    crate::i18n::tr("Gradle 单模块服务", "Gradle single-module service").into()
                };
                candidates.push(ScannedServiceCandidate {
                    name,
                    kind: "java_gradle".into(),
                    root_dir: root_str.clone(),
                    working_dir: root_str,
                    module_name: String::new(),
                    command: format!("{gradle_cmd} {task}"),
                    pre_command: format!("{gradle_cmd} assemble -x test"),
                    expected_port: spring_meta.server_port,
                    description: desc,
                    recommended: is_runnable,
                });
            }
        }
        scan_jars_in_dir(gradle_root, gradle_root, false, candidates, visited_jars);
        return;
    }

    let sibling_names: Vec<String> = includes
        .iter()
        .map(|s| s.rsplit(':').next().unwrap_or(s).to_string())
        .collect();

    for mod_spec in includes {
        let rel = custom_dirs
            .get(&mod_spec)
            .cloned()
            .unwrap_or_else(|| mod_spec.trim_start_matches(':').replace(':', "/"));
        let mod_dir = gradle_root.join(&rel);
        if !mod_dir.is_dir() || !visited.insert(normalize_path_key(&mod_dir)) {
            continue;
        }

        let build_txt = read_gradle_build_file(&mod_dir).unwrap_or_default();
        let clean = strip_gradle_comments(&build_txt);
        let entry = find_java_main_entry(&mod_dir);
        let spring_meta = inspect_spring_config(&mod_dir);
        let has_cfg = !spring_meta.config_files.is_empty();
        let has_boot_plugin = gradle_has_boot_plugin(&clean);
        let boot_disabled = gradle_boot_jar_disabled(&clean);
        let has_app_plugin = gradle_has_application_plugin(&clean);

        let is_boot_entry = entry.as_ref().map(|e| e.is_spring_boot).unwrap_or(false);
        let is_runnable_boot =
            is_boot_entry || (has_boot_plugin && !boot_disabled && (entry.is_some() || has_cfg));
        let is_runnable_app = !is_runnable_boot && has_app_plugin && entry.is_some();
        let is_runnable = is_runnable_boot || is_runnable_app;

        let raw_name = mod_spec
            .rsplit(':')
            .next()
            .filter(|s| !s.is_empty())
            .unwrap_or(&rel)
            .to_string();
        let archive_name = parse_gradle_archive_base_name(&clean);
        let (name, name_src) = if is_runnable {
            resolve_real_java_service_name(
                &raw_name,
                &spring_meta,
                archive_name.as_deref(),
                entry.as_ref(),
                root_project_name.as_deref(),
                dir_name,
                &sibling_names,
            )
        } else {
            (
                raw_name.clone(),
                crate::i18n::tr("模块目录", "module directory"),
            )
        };

        let src_note = if is_runnable && name != raw_name {
            crate::tf!(" · 识别自 {name_src}", " · from {name_src}")
        } else {
            String::new()
        };

        let (command, pre_command, desc) = if is_runnable_boot {
            let entry_hint = entry
                .as_ref()
                .map(|e| format!(" · {}", e.class_name))
                .unwrap_or_default();
            (
                format!("{gradle_cmd} {mod_spec}:bootRun"),
                format!("{gradle_cmd} {mod_spec}:assemble -x test"),
                crate::tf!(
                    "Gradle Spring Boot 启动模块{entry_hint} ({mod_spec}{src_note})",
                    "Gradle Spring Boot entrypoint{entry_hint} ({mod_spec}{src_note})"
                ),
            )
        } else if is_runnable_app {
            let entry_hint = entry
                .as_ref()
                .map(|e| format!(" · {}", e.class_name))
                .unwrap_or_default();
            (
                format!("{gradle_cmd} {mod_spec}:run"),
                format!("{gradle_cmd} {mod_spec}:assemble -x test"),
                crate::tf!(
                    "Gradle Application 模块{entry_hint} ({mod_spec}{src_note})",
                    "Gradle Application module{entry_hint} ({mod_spec}{src_note})"
                ),
            )
        } else {
            (
                format!("{gradle_cmd} {mod_spec}:compileJava"),
                format!("{gradle_cmd} {mod_spec}:assemble -x test"),
                crate::tf!(
                    "Gradle 库/分层模块（无启动类 · {mod_spec}）",
                    "Gradle library module (no entrypoint · {mod_spec})"
                ),
            )
        };

        candidates.push(ScannedServiceCandidate {
            name,
            kind: "java_gradle".into(),
            root_dir: root_str.clone(),
            working_dir: root_str.clone(),
            module_name: mod_spec,
            command,
            pre_command,
            expected_port: spring_meta.server_port,
            description: desc,
            recommended: is_runnable,
        });

        scan_jars_in_dir(&mod_dir, gradle_root, false, candidates, visited_jars);
    }
}

// -----------------------------------------------------------------------------
// Executable JAR Scanner
// -----------------------------------------------------------------------------

fn scan_jars_in_dir(
    module_dir: &Path,
    project_root: &Path,
    recommend_by_default: bool,
    candidates: &mut Vec<ScannedServiceCandidate>,
    visited_jars: &mut HashSet<String>,
) {
    for rel_sub in ["target", "build/libs"] {
        let jar_dir = module_dir.join(rel_sub);
        let Ok(entries) = fs::read_dir(&jar_dir) else {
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
                || lower.ends_with("-sources.jar")
                || lower.ends_with("-javadoc.jar")
                || lower.ends_with("-plain.jar")
                || lower.ends_with("-tests.jar")
                || lower.ends_with(".jar.original")
            {
                continue;
            }
            let key = normalize_path_key(&path);
            if !visited_jars.insert(key) {
                continue;
            }

            let stem = path
                .file_stem()
                .and_then(|s| s.to_str())
                .unwrap_or(fname)
                .to_string();
            let working_dir = display_path(&jar_dir);
            let root_dir = display_path(project_root);
            let cmd = if fname.contains(' ') {
                format!("java -jar \"{fname}\"")
            } else {
                format!("java -jar {fname}")
            };

            candidates.push(ScannedServiceCandidate {
                name: format!("{stem} (JAR)"),
                kind: "java_jar".into(),
                root_dir,
                working_dir,
                module_name: String::new(),
                command: cmd,
                pre_command: String::new(),
                expected_port: detect_spring_port(module_dir),
                description: crate::tf!(
                    "可执行 JAR ({rel_sub}/{fname})",
                    "Executable JAR ({rel_sub}/{fname})"
                ),
                recommended: recommend_by_default,
            });
        }
    }
}

// -----------------------------------------------------------------------------
// Node.js Single Package & Monorepo Scanner
// -----------------------------------------------------------------------------

fn detect_package_manager(pkg_dir: &Path, workspace_root: &Path) -> &'static str {
    for dir in [pkg_dir, workspace_root] {
        if dir.join("pnpm-lock.yaml").is_file() {
            return "pnpm";
        }
        if dir.join("yarn.lock").is_file() {
            return "yarn";
        }
        if dir.join("bun.lockb").is_file() || dir.join("bun.lock").is_file() {
            return "bun";
        }
        if dir.join("package-lock.json").is_file() {
            return "npm";
        }
    }
    "npm"
}

fn expand_workspace_patterns(root: &Path, patterns: &[String]) -> Vec<PathBuf> {
    let mut dirs = Vec::new();
    let mut seen: HashSet<String> = HashSet::new();
    seen.insert(normalize_path_key(root));
    for raw in patterns {
        let pat = raw.trim().trim_matches(['"', '\'']);
        if pat.is_empty() || pat.starts_with('!') {
            continue;
        }
        if let Some(prefix) = pat.strip_suffix("/*").or_else(|| pat.strip_suffix("/**")) {
            let parent = root.join(prefix);
            if let Ok(entries) = fs::read_dir(&parent) {
                let mut children: Vec<PathBuf> = entries
                    .flatten()
                    .map(|e| e.path())
                    .filter(|p| p.is_dir() && !is_ignored_dir(p))
                    .collect();
                children.sort();
                for child in children {
                    if seen.insert(normalize_path_key(&child)) {
                        dirs.push(child);
                    }
                }
            }
        } else {
            let direct = root.join(pat);
            if direct.is_dir()
                && !is_ignored_dir(&direct)
                && seen.insert(normalize_path_key(&direct))
            {
                dirs.push(direct);
            }
        }
    }
    dirs
}

fn parse_pnpm_workspace_yaml(root: &Path) -> Vec<String> {
    let p = root.join("pnpm-workspace.yaml");
    let Ok(content) = fs::read_to_string(p) else {
        return Vec::new();
    };
    let mut patterns = Vec::new();
    let mut in_packages = false;
    for line in content.lines() {
        let trimmed = line.trim();
        if trimmed.is_empty() || trimmed.starts_with('#') {
            continue;
        }
        if trimmed.starts_with("packages:") {
            in_packages = true;
            continue;
        }
        if in_packages {
            if let Some(rest) = trimmed.strip_prefix('-') {
                let item = rest.trim().trim_matches(['"', '\'']);
                if !item.is_empty() {
                    patterns.push(item.to_string());
                }
            } else if !line.starts_with(' ') && !line.starts_with('\t') {
                in_packages = false;
            }
        }
    }
    patterns
}

fn detect_vite_config_port(pkg_dir: &Path) -> Option<u16> {
    static RE_PORT: OnceLock<Regex> = OnceLock::new();
    let re = RE_PORT.get_or_init(|| Regex::new(r"\bport\s*:\s*([0-9]{2,5})").unwrap());
    for fname in [
        "vite.config.ts",
        "vite.config.mts",
        "vite.config.js",
        "vite.config.mjs",
    ] {
        if let Ok(content) = fs::read_to_string(pkg_dir.join(fname)) {
            if let Some(cap) = re.captures(&content) {
                if let Ok(p) = cap[1].parse::<u16>() {
                    if p > 0 {
                        return Some(p);
                    }
                }
            }
        }
    }
    None
}

fn extract_node_port(pkg_dir: &Path, script_cmd: &str, pkg: &Value) -> Option<u16> {
    static RE_FLAG_PORT: OnceLock<Regex> = OnceLock::new();
    let re = RE_FLAG_PORT
        .get_or_init(|| Regex::new(r"(?:--port|-p|PORT=)\s*=?\s*([0-9]{2,5})").unwrap());
    if let Some(c) = re.captures(script_cmd) {
        if let Ok(p) = c[1].parse::<u16>() {
            if p > 0 {
                return Some(p);
            }
        }
    }
    if let Some(vp) = detect_vite_config_port(pkg_dir) {
        return Some(vp);
    }
    let lower = script_cmd.to_ascii_lowercase();
    if lower.contains("vite") {
        return Some(5173);
    }
    if lower.contains("next ") || lower == "next" || lower.contains("react-scripts") {
        return Some(3000);
    }
    if lower.contains("nuxt") {
        return Some(3000);
    }
    if lower.contains("vue-cli-service") {
        return Some(8080);
    }
    if pkg
        .get("devDependencies")
        .and_then(|d| d.get("vite"))
        .is_some()
    {
        return Some(5173);
    }
    None
}

fn scan_node_workspace(
    ws_root: &Path,
    project_root: &Path,
    candidates: &mut Vec<ScannedServiceCandidate>,
    visited: &mut HashSet<String>,
) {
    let mut patterns = parse_pnpm_workspace_yaml(ws_root);

    if let Ok(raw) = fs::read_to_string(ws_root.join("package.json")) {
        if let Ok(pkg) = serde_json::from_str::<Value>(&raw) {
            if let Some(ws) = pkg.get("workspaces") {
                if let Some(arr) = ws.as_array() {
                    for v in arr {
                        if let Some(s) = v.as_str() {
                            patterns.push(s.to_string());
                        }
                    }
                } else if let Some(arr) = ws.get("packages").and_then(|p| p.as_array()) {
                    for v in arr {
                        if let Some(s) = v.as_str() {
                            patterns.push(s.to_string());
                        }
                    }
                }
            }
        }
    }

    if ws_root.join("package.json").is_file() {
        scan_node_package(ws_root, ws_root, candidates, visited);
    }

    let child_dirs = expand_workspace_patterns(ws_root, &patterns);
    for dir in child_dirs {
        if dir.join("package.json").is_file() {
            scan_node_package(&dir, ws_root, candidates, visited);
        }
    }

    let _ = project_root;
    visited.insert(normalize_path_key(ws_root));
}

fn scan_node_package(
    pkg_dir: &Path,
    ws_root: &Path,
    candidates: &mut Vec<ScannedServiceCandidate>,
    visited: &mut HashSet<String>,
) {
    let key = normalize_path_key(pkg_dir);
    if !visited.insert(key) {
        return;
    }

    let Ok(raw) = fs::read_to_string(pkg_dir.join("package.json")) else {
        return;
    };
    let Ok(pkg) = serde_json::from_str::<Value>(&raw) else {
        return;
    };

    let Some(scripts) = pkg.get("scripts").and_then(|s| s.as_object()) else {
        return;
    };

    let preferred_scripts = ["dev", "serve", "start", "dev:local", "start:dev"];
    let chosen = preferred_scripts
        .iter()
        .find_map(|&k| scripts.get(k).and_then(|v| v.as_str()).map(|cmd| (k, cmd)));

    let Some((script_name, script_body)) = chosen else {
        return;
    };

    let pm = detect_package_manager(pkg_dir, ws_root);
    let pkg_name = pkg
        .get("name")
        .and_then(|v| v.as_str())
        .map(str::trim)
        .filter(|s| !s.is_empty())
        .map(str::to_string)
        .unwrap_or_else(|| {
            pkg_dir
                .file_name()
                .and_then(|n| n.to_str())
                .unwrap_or("node-app")
                .to_string()
        });

    let working_dir = display_path(pkg_dir);
    let root_dir = display_path(ws_root);
    let rel_mod = pkg_dir
        .strip_prefix(ws_root)
        .ok()
        .map(|p| p.to_string_lossy().replace('\\', "/"))
        .unwrap_or_default();

    let port = extract_node_port(pkg_dir, script_body, &pkg);
    let command = format!("{pm} run {script_name}");

    candidates.push(ScannedServiceCandidate {
        name: pkg_name,
        kind: "node".into(),
        root_dir,
        working_dir,
        module_name: rel_mod,
        command,
        pre_command: format!("{pm} install"),
        expected_port: port,
        description: crate::tf!(
            "Node.js 前端/服务 ({pm} · {script_name})",
            "Node.js App / Service ({pm} · {script_name})"
        ),
        recommended: true,
    });
}

// -----------------------------------------------------------------------------
// Python Service Scanner (FastAPI / Uvicorn / Django / Flask / Streamlit / Script)
// -----------------------------------------------------------------------------

fn has_python_project_markers(dir: &Path) -> bool {
    [
        "pyproject.toml",
        "requirements.txt",
        "manage.py",
        "Pipfile",
        "setup.py",
    ]
    .iter()
    .any(|f| dir.join(f).is_file())
}

pub(crate) fn parse_pyproject_name(content: &str) -> Option<String> {
    let mut section = "";
    for raw_line in content.lines() {
        let line = raw_line.trim();
        if line.is_empty() || line.starts_with('#') {
            continue;
        }
        if line.starts_with('[') && line.ends_with(']') {
            section = line.trim_matches(['[', ']']).trim();
            continue;
        }
        if matches!(section, "project" | "tool.poetry") {
            if let Some(rest) = line.strip_prefix("name") {
                let rest = rest.trim_start();
                if let Some(val) = rest.strip_prefix('=') {
                    let clean = val
                        .split('#')
                        .next()
                        .unwrap_or("")
                        .trim()
                        .trim_matches(['"', '\''])
                        .trim();
                    if !clean.is_empty() {
                        return Some(clean.to_string());
                    }
                }
            }
        }
    }
    None
}

fn extract_dotenv_port(dir: &Path) -> Option<u16> {
    for fname in [".env", ".env.local", ".env.development"] {
        let Ok(content) = fs::read_to_string(dir.join(fname)) else {
            continue;
        };
        for raw in content.lines() {
            let line = raw.trim();
            if line.is_empty() || line.starts_with('#') {
                continue;
            }
            if let Some((k, v)) = line.split_once('=') {
                let key = k.trim().to_ascii_uppercase();
                if matches!(
                    key.as_str(),
                    "PORT" | "APP_PORT" | "SERVER_PORT" | "API_PORT"
                ) {
                    if let Ok(port) = v.trim().trim_matches(['"', '\'']).parse::<u16>() {
                        if port > 0 {
                            return Some(port);
                        }
                    }
                }
            }
        }
    }
    None
}

fn find_fastapi_target(py_dir: &Path) -> Option<String> {
    let candidates = [
        ("app/main.py", "app.main"),
        ("main.py", "main"),
        ("src/main.py", "src.main"),
        ("api/main.py", "api.main"),
        ("app/app.py", "app.app"),
        ("app.py", "app"),
        ("server.py", "server"),
        ("src/app.py", "src.app"),
    ];
    let mut fallback: Option<String> = None;
    for (rel, module_path) in candidates {
        let p = py_dir.join(rel);
        let Ok(content) = fs::read_to_string(&p) else {
            continue;
        };
        if content.contains("FastAPI(") || content.contains("Starlette(") {
            return Some(format!("{module_path}:app"));
        }
        if fallback.is_none() {
            fallback = Some(format!("{module_path}:app"));
        }
    }
    fallback
}

fn find_first_existing_py<'a>(py_dir: &Path, names: &'a [&'a str]) -> Option<&'a str> {
    names.iter().copied().find(|rel| py_dir.join(rel).is_file())
}

fn scan_python_project(
    py_dir: &Path,
    project_root: &Path,
    candidates: &mut Vec<ScannedServiceCandidate>,
    visited: &mut HashSet<String>,
) {
    let key = normalize_path_key(py_dir);
    if !visited.insert(key) {
        return;
    }

    let pyproject = fs::read_to_string(py_dir.join("pyproject.toml")).unwrap_or_default();
    let requirements = fs::read_to_string(py_dir.join("requirements.txt")).unwrap_or_default();
    let deps_low = format!(
        "{}\n{}",
        pyproject.to_ascii_lowercase(),
        requirements.to_ascii_lowercase()
    );

    let has_uv = py_dir.join("uv.lock").is_file()
        || project_root.join("uv.lock").is_file()
        || deps_low.contains("[tool.uv]");
    let has_poetry = py_dir.join("poetry.lock").is_file()
        || project_root.join("poetry.lock").is_file()
        || deps_low.contains("[tool.poetry]");
    let has_venv = crate::toolchain::find_local_python_venv(py_dir, project_root).is_some();

    let runner_label = if has_uv {
        "uv"
    } else if has_poetry {
        "Poetry"
    } else if has_venv {
        ".venv"
    } else {
        "Python"
    };
    let py_bin = if cfg!(windows) { "python" } else { "python3" };
    let pip_cmd = if cfg!(windows) {
        "pip"
    } else {
        "python3 -m pip"
    };
    let pre_command = if has_uv {
        "uv sync".to_string()
    } else if has_poetry {
        "poetry install".to_string()
    } else if py_dir.join("requirements.txt").is_file() {
        format!("{pip_cmd} install -r requirements.txt")
    } else if py_dir.join("pyproject.toml").is_file() {
        format!("{pip_cmd} install -e .")
    } else {
        String::new()
    };

    let run_mod = |module: &str, args: &str| -> String {
        if has_uv {
            format!("uv run {module} {args}")
        } else if has_poetry {
            format!("poetry run {module} {args}")
        } else {
            format!("{py_bin} -m {module} {args}")
        }
    };
    let run_py = |script_and_args: &str| -> String {
        if has_uv {
            format!("uv run python {script_and_args}")
        } else if has_poetry {
            format!("poetry run python {script_and_args}")
        } else {
            format!("{py_bin} {script_and_args}")
        }
    };

    let env_port = extract_dotenv_port(py_dir);
    let has_manage_py = py_dir.join("manage.py").is_file();
    let fastapi_target = find_fastapi_target(py_dir);
    let is_fastapi = deps_low.contains("fastapi")
        || deps_low.contains("uvicorn")
        || fastapi_target.as_ref().is_some_and(|_| {
            [
                "app/main.py",
                "main.py",
                "src/main.py",
                "api/main.py",
                "app.py",
            ]
            .iter()
            .filter_map(|rel| fs::read_to_string(py_dir.join(rel)).ok())
            .any(|c| c.contains("FastAPI("))
        });

    let (command, expected_port, framework_desc) = if has_manage_py {
        let port = env_port.unwrap_or(8000);
        (
            run_py(&format!("manage.py runserver 0.0.0.0:{port}")),
            Some(port),
            format!("Python · Django ({runner_label})"),
        )
    } else if is_fastapi {
        let target = fastapi_target.unwrap_or_else(|| "main:app".into());
        let port = env_port.unwrap_or(8000);
        (
            run_mod(
                "uvicorn",
                &format!("{target} --reload --host 0.0.0.0 --port {port}"),
            ),
            Some(port),
            format!("Python · FastAPI / Uvicorn ({runner_label})"),
        )
    } else if deps_low.contains("streamlit") {
        let entry = find_first_existing_py(
            py_dir,
            &[
                "app.py",
                "main.py",
                "streamlit_app.py",
                "Home.py",
                "src/app.py",
            ],
        )
        .unwrap_or("app.py");
        let port = env_port.unwrap_or(8501);
        (
            run_mod("streamlit", &format!("run {entry} --server.port {port}")),
            Some(port),
            format!("Python · Streamlit ({runner_label})"),
        )
    } else if deps_low.contains("flask") {
        let entry = find_first_existing_py(py_dir, &["app.py", "wsgi.py", "main.py", "server.py"])
            .unwrap_or("app.py");
        let app_mod = entry.trim_end_matches(".py").replace('/', ".");
        let port = env_port.unwrap_or(5000);
        (
            run_mod(
                "flask",
                &format!("--app {app_mod} run --debug --host 0.0.0.0 --port {port}"),
            ),
            Some(port),
            format!("Python · Flask ({runner_label})"),
        )
    } else if let Some(entry) = find_first_existing_py(
        py_dir,
        &[
            "main.py",
            "app.py",
            "server.py",
            "run.py",
            "app/main.py",
            "src/main.py",
        ],
    ) {
        (
            run_py(entry),
            env_port,
            crate::tf!(
                "Python 应用 ({runner_label} · {entry})",
                "Python App ({runner_label} · {entry})"
            ),
        )
    } else {
        // Pure Python library without a runnable server/entry script — avoid noisy candidates.
        return;
    };

    let name = parse_pyproject_name(&pyproject).unwrap_or_else(|| {
        py_dir
            .file_name()
            .and_then(|n| n.to_str())
            .unwrap_or("python-service")
            .to_string()
    });
    let rel_mod = py_dir
        .strip_prefix(project_root)
        .ok()
        .map(|p| p.to_string_lossy().replace('\\', "/"))
        .unwrap_or_default();

    candidates.push(ScannedServiceCandidate {
        name,
        kind: "python".into(),
        root_dir: display_path(project_root),
        working_dir: display_path(py_dir),
        module_name: rel_mod,
        command,
        pre_command,
        expected_port,
        description: framework_desc,
        recommended: true,
    });
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn scans_maven_multi_module_gradle_and_node_pnpm() {
        let tmp = tempfile::tempdir().unwrap();
        let root = tmp.path();

        // 1. Maven multi-module backend under `backend/` (2-level nesting + library module with web starter)
        let backend = root.join("backend");
        fs::create_dir_all(backend.join("gateway/src/main/java/com/demo")).unwrap();
        fs::create_dir_all(backend.join("gateway/src/main/resources")).unwrap();
        fs::create_dir_all(backend.join("services/user-service/src/main/java/com/demo")).unwrap();
        fs::create_dir_all(backend.join("services/user-service/src/main/resources")).unwrap();
        fs::create_dir_all(backend.join("common-web/src/main/java/com/demo")).unwrap();
        fs::write(backend.join("mvnw.cmd"), "@echo off\n").unwrap();
        fs::write(
            backend.join("pom.xml"),
            r#"<project>
                <artifactId>mall-parent</artifactId>
                <packaging>pom</packaging>
                <modules>
                    <module>gateway</module>
                    <module>services</module>
                    <module>common-web</module>
                    <!-- <module>ignored-commented</module> -->
                </modules>
            </project>"#,
        )
        .unwrap();
        fs::write(
            backend.join("gateway/pom.xml"),
            r#"<project>
                <parent><artifactId>mall-parent</artifactId></parent>
                <artifactId>mall-gateway</artifactId>
                <build><plugins><plugin><artifactId>spring-boot-maven-plugin</artifactId></plugin></plugins></build>
            </project>"#,
        )
        .unwrap();
        fs::write(
            backend.join("gateway/src/main/java/com/demo/GatewayApplication.java"),
            "@SpringBootApplication\npublic class GatewayApplication { public static void main(String[] args) {} }",
        )
        .unwrap();
        fs::write(
            backend.join("gateway/src/main/resources/application.yml"),
            "spring:\n  redis:\n    port: 6379\nserver:\n  port: 8080\n",
        )
        .unwrap();
        fs::write(
            backend.join("services/pom.xml"),
            r#"<project>
                <artifactId>mall-services</artifactId>
                <packaging>pom</packaging>
                <modules><module>user-service</module></modules>
            </project>"#,
        )
        .unwrap();
        fs::write(
            backend.join("services/user-service/pom.xml"),
            r#"<project>
                <parent><artifactId>mall-services</artifactId></parent>
                <artifactId>user-service</artifactId>
                <dependencies><dependency><artifactId>spring-boot-starter-web</artifactId></dependency></dependencies>
            </project>"#,
        )
        .unwrap();
        fs::write(
            backend.join("services/user-service/src/main/java/com/demo/UserApp.java"),
            "@SpringBootApplication\npublic class UserApp {}",
        )
        .unwrap();
        fs::write(
            backend.join("services/user-service/src/main/resources/application.properties"),
            "server.port=8082\n",
        )
        .unwrap();
        // Library module that declares spring-boot-starter-web ONLY for annotations (no @SpringBootApplication)
        fs::write(
            backend.join("common-web/pom.xml"),
            r#"<project><artifactId>common-web</artifactId><dependencies><dependency><artifactId>spring-boot-starter-web</artifactId></dependency></dependencies></project>"#,
        )
        .unwrap();
        fs::write(
            backend.join("common-web/src/main/java/com/demo/BaseController.java"),
            "public class BaseController {}",
        )
        .unwrap();

        // 2. COLA / DDD Gradle multi-project (app / controller / infrastructure libraries + runnable start module)
        let gradle = root.join("cola-demo");
        fs::create_dir_all(gradle.join("demo-app/src/main/java/com/demo")).unwrap();
        fs::create_dir_all(gradle.join("demo-controller/src/main/java/com/demo")).unwrap();
        fs::create_dir_all(gradle.join("demo-infrastructure/src/main/java/com/demo")).unwrap();
        fs::create_dir_all(gradle.join("start/src/main/java/com/demo")).unwrap();
        fs::create_dir_all(gradle.join("start/src/main/resources")).unwrap();
        fs::write(gradle.join("gradlew.bat"), "@echo off\n").unwrap();
        fs::write(
            gradle.join("settings.gradle"),
            "rootProject.name = 'cola-demo'\ninclude 'demo-app', 'demo-controller', 'demo-infrastructure', 'start'\n",
        )
        .unwrap();
        // DDD library modules depend on spring-boot-starter, NOT boot plugin & NO @SpringBootApplication
        fs::write(
            gradle.join("demo-app/build.gradle"),
            "dependencies { implementation 'org.springframework.boot:spring-boot-starter' }\n",
        )
        .unwrap();
        fs::write(
            gradle.join("demo-controller/build.gradle"),
            "dependencies { implementation 'org.springframework.boot:spring-boot-starter-web' }\n",
        )
        .unwrap();
        fs::write(
            gradle.join("demo-infrastructure/build.gradle"),
            "plugins { id 'org.springframework.boot' }\nbootJar { enabled = false }\n",
        )
        .unwrap();
        // Real runnable `start` module
        fs::write(
            gradle.join("start/build.gradle"),
            "plugins { id 'org.springframework.boot' version '3.3.0' }\n",
        )
        .unwrap();
        fs::write(
            gradle.join("start/src/main/java/com/demo/Application.java"),
            "@SpringBootApplication\npublic class Application { public static void main(String[] args) {} }\n",
        )
        .unwrap();
        fs::write(
            gradle.join("start/src/main/resources/application.yml"),
            "server:\n  port: 8787\n",
        )
        .unwrap();

        // 3. Node.js frontend with pnpm-lock.yaml under `frontend/`
        let fe = root.join("frontend");
        fs::create_dir_all(&fe).unwrap();
        fs::write(fe.join("pnpm-lock.yaml"), "lockfileVersion: '9.0'\n").unwrap();
        fs::write(
            fe.join("package.json"),
            r#"{"name":"admin-web","scripts":{"dev":"vite --port 5175","build":"vite build"}}"#,
        )
        .unwrap();

        let res = scan_directory(root).unwrap();

        // Maven checks: gateway & user-service recommended, common-web library NOT recommended
        let gw = res
            .candidates
            .iter()
            .find(|c| c.name == "mall-gateway")
            .unwrap();
        assert_eq!(gw.expected_port, Some(8080)); // Did NOT falsely grab redis port 6379
        assert!(gw.recommended);

        let user = res
            .candidates
            .iter()
            .find(|c| c.name == "user-service")
            .unwrap();
        assert_eq!(user.module_name, "services/user-service");
        assert!(user.recommended);

        let common_web = res
            .candidates
            .iter()
            .find(|c| c.name == "common-web")
            .unwrap();
        assert!(
            !common_web.recommended,
            "library module with starter-web must NOT be recommended"
        );

        // COLA / DDD Gradle checks: ONLY `:start` is recommended, AND its generic name `start`
        // resolves to the real project/service name (`cola-demo`) instead of bare `start`.
        let start = res
            .candidates
            .iter()
            .find(|c| c.module_name == ":start")
            .unwrap();
        assert_eq!(start.name, "cola-demo");
        assert!(start.recommended);
        assert_eq!(start.expected_port, Some(8787));
        assert!(start.command.contains(":start:bootRun"));
        assert!(start.description.contains("Application"));

        // Verify `spring.application.name` takes highest precedence when declared
        fs::write(
            gradle.join("start/src/main/resources/application.yml"),
            "spring:\n  application:\n    name: ${APP_NAME:demo-core-backend}\nserver:\n  port: 8787\n",
        )
        .unwrap();
        let res2 = scan_directory(&gradle).unwrap();
        let start2 = res2
            .candidates
            .iter()
            .find(|c| c.module_name == ":start")
            .unwrap();
        assert_eq!(start2.name, "demo-core-backend");

        for lib_name in ["demo-app", "demo-controller", "demo-infrastructure"] {
            let lib = res.candidates.iter().find(|c| c.name == lib_name).unwrap();
            assert!(
                !lib.recommended,
                "DDD library module `{lib_name}` must NOT be marked recommended"
            );
            assert!(
                !lib.command.contains("bootRun"),
                "library module `{lib_name}` should not default to bootRun"
            );
        }

        // Node pnpm frontend
        let web = res
            .candidates
            .iter()
            .find(|c| c.name == "admin-web")
            .unwrap();
        assert_eq!(web.command, "pnpm run dev");
        assert_eq!(web.expected_port, Some(5175));
        assert!(web.recommended);
    }

    #[test]
    fn scans_python_fastapi_uv_django_and_skips_libraries_and_venv() {
        let tmp = tempfile::tempdir().unwrap();
        let root = tmp.path();

        // 1. FastAPI + uv service under `services/ai-agent`
        let fastapi = root.join("services/ai-agent");
        fs::create_dir_all(fastapi.join("app")).unwrap();
        fs::create_dir_all(fastapi.join(".venv/Scripts")).unwrap();
        fs::write(fastapi.join("uv.lock"), "version = 1\n").unwrap();
        fs::write(
            fastapi.join("pyproject.toml"),
            r#"[project]
name = "ai-agent-api"
dependencies = ["fastapi>=0.115", "uvicorn[standard]"]
"#,
        )
        .unwrap();
        fs::write(
            fastapi.join("app/main.py"),
            "from fastapi import FastAPI\napp = FastAPI()\n",
        )
        .unwrap();
        fs::write(fastapi.join(".env"), "PORT=8099\n").unwrap();

        // 2. Django service under `cms`
        let django = root.join("cms");
        fs::create_dir_all(&django).unwrap();
        fs::write(django.join("manage.py"), "#!/usr/bin/env python\n").unwrap();
        fs::write(django.join("requirements.txt"), "Django==5.1\n").unwrap();

        // 3. Pure Python utility library without runnable entry -> must be ignored
        let lib = root.join("shared-py-utils");
        fs::create_dir_all(lib.join("pkg")).unwrap();
        fs::write(lib.join("pyproject.toml"), "[project]\nname = \"py-lib\"\n").unwrap();

        let res = scan_directory(root).unwrap();
        let api = res
            .candidates
            .iter()
            .find(|c| c.name == "ai-agent-api")
            .expect("FastAPI service must be discovered");
        assert_eq!(api.kind, "python");
        assert_eq!(
            api.command,
            "uv run uvicorn app.main:app --reload --host 0.0.0.0 --port 8099"
        );
        assert_eq!(api.pre_command, "uv sync");
        assert_eq!(api.expected_port, Some(8099));
        assert!(api.recommended);

        let cms = res
            .candidates
            .iter()
            .find(|c| c.name == "cms")
            .expect("Django service must be discovered");
        assert_eq!(cms.kind, "python");
        if cfg!(windows) {
            assert_eq!(cms.command, "python manage.py runserver 0.0.0.0:8000");
            assert_eq!(cms.pre_command, "pip install -r requirements.txt");
        } else {
            assert_eq!(cms.command, "python3 manage.py runserver 0.0.0.0:8000");
            assert_eq!(
                cms.pre_command,
                "python3 -m pip install -r requirements.txt"
            );
        }
        assert_eq!(cms.expected_port, Some(8000));

        assert!(
            res.candidates.iter().all(|c| c.name != "py-lib"),
            "non-runnable Python library must not pollute candidates"
        );
    }

    #[test]
    fn scans_spaced_paths_uppercase_jar_yaml_placeholders_and_python_frameworks() {
        let tmp = tempfile::tempdir().unwrap();
        let root = tmp.path().join("项目 空间");
        fs::create_dir_all(&root).unwrap();

        // 1. Maven multi-module with space in module path + uppercase .JAR in target
        let mvn = root.join("java backend");
        fs::create_dir_all(mvn.join("order api/src/main/java/com/demo")).unwrap();
        fs::create_dir_all(mvn.join("order api/src/main/resources")).unwrap();
        fs::create_dir_all(mvn.join("order api/target")).unwrap();
        fs::write(
            mvn.join("pom.xml"),
            "<project><artifactId>root</artifactId><packaging>pom</packaging><modules><module>order api</module></modules></project>",
        )
        .unwrap();
        fs::write(
            mvn.join("order api/pom.xml"),
            "<project><artifactId>order-api</artifactId><build><plugins><plugin><artifactId>spring-boot-maven-plugin</artifactId></plugin></plugins></build></project>",
        )
        .unwrap();
        fs::write(
            mvn.join("order api/src/main/java/com/demo/OrderApp.java"),
            "@SpringBootApplication\npublic class OrderApp {}",
        )
        .unwrap();
        fs::write(
            mvn.join("order api/src/main/resources/application.yml"),
            "server:\n  port: ${PORT:8091} # inline comment\n---\nspring:\n  application:\n    name: order-core\n",
        )
        .unwrap();
        fs::write(mvn.join("order api/target/My Service.JAR"), b"jar").unwrap();

        // 2. Python Flask & Streamlit services
        let flask = root.join("flask-web");
        fs::create_dir_all(&flask).unwrap();
        fs::write(flask.join("requirements.txt"), "Flask==3.0\n").unwrap();
        fs::write(flask.join("app.py"), "from flask import Flask\n").unwrap();

        let st = root.join("dash-ui");
        fs::create_dir_all(&st).unwrap();
        fs::write(st.join("requirements.txt"), "streamlit==1.40\n").unwrap();
        fs::write(st.join("Home.py"), "import streamlit as st\n").unwrap();

        let res = scan_directory(&root).unwrap();

        let order = res
            .candidates
            .iter()
            .find(|c| c.kind == "java_maven" && c.module_name == "order api")
            .expect("spaced Maven module must be scanned");
        assert_eq!(order.name, "order-core");
        assert_eq!(order.expected_port, Some(8091));
        assert!(order.command.contains("-pl \"order api\""));
        assert!(order.pre_command.contains("-pl \"order api\""));

        let jar = res
            .candidates
            .iter()
            .find(|c| c.kind == "java_jar")
            .expect("uppercase .JAR must be scanned");
        assert_eq!(jar.name, "My Service (JAR)");
        assert_eq!(jar.command, "java -jar \"My Service.JAR\"");

        let flask_svc = res
            .candidates
            .iter()
            .find(|c| c.name == "flask-web")
            .expect("Flask app must be scanned");
        assert_eq!(flask_svc.expected_port, Some(5000));
        assert!(flask_svc.command.contains("flask --app app run"));

        let st_svc = res
            .candidates
            .iter()
            .find(|c| c.name == "dash-ui")
            .expect("Streamlit app must be scanned");
        assert_eq!(st_svc.expected_port, Some(8501));
        assert!(st_svc
            .command
            .contains("streamlit run Home.py --server.port 8501"));
    }

    #[cfg(unix)]
    #[test]
    fn scanner_terminates_and_deduplicates_on_symlink_cycles_and_self_modules() {
        use std::os::unix::fs::symlink;

        let tmp = tempfile::tempdir().unwrap();
        let root = tmp.path();

        // 1. Java Maven project with self-referential `<module>.</module>`, duplicate module,
        //    and a symlink cycle inside `src/main/java`.
        let mvn = root.join("backend");
        fs::create_dir_all(mvn.join("api/src/main/java/com/demo")).unwrap();
        fs::write(
            mvn.join("pom.xml"),
            "<project><artifactId>root</artifactId><packaging>pom</packaging><modules><module>.</module><module>api</module><module>api-link</module></modules></project>",
        )
        .unwrap();
        fs::write(
            mvn.join("api/pom.xml"),
            "<project><artifactId>demo-api</artifactId><build><plugins><plugin><artifactId>spring-boot-maven-plugin</artifactId></plugin></plugins></build></project>",
        )
        .unwrap();
        fs::write(
            mvn.join("api/src/main/java/com/demo/DemoApp.java"),
            "@SpringBootApplication\npublic class DemoApp {}",
        )
        .unwrap();
        // Symlink loop inside Java source tree + symlinked duplicate module + broken symlink
        symlink(
            mvn.join("api/src/main/java"),
            mvn.join("api/src/main/java/com/demo/loop"),
        )
        .unwrap();
        symlink(mvn.join("api"), mvn.join("api-link")).unwrap();
        symlink(
            mvn.join("nonexistent-target"),
            mvn.join("api/src/main/java/broken"),
        )
        .unwrap();

        // 2. Container subdir `apps` containing a symlink back to `root` + a real web package.
        let web = root.join("apps/web");
        fs::create_dir_all(&web).unwrap();
        fs::write(
            web.join("package.json"),
            r#"{"name":"web-app","scripts":{"dev":"vite --port 5173"}}"#,
        )
        .unwrap();
        symlink(root, root.join("apps/self-root")).unwrap();
        symlink(root, root.join("root-loop")).unwrap();

        let res = scan_directory(root).expect("scan_directory must not hang on symlink cycles");
        let maven_matches: Vec<_> = res
            .candidates
            .iter()
            .filter(|c| c.kind == "java_maven")
            .collect();
        assert_eq!(
            maven_matches.len(),
            1,
            "duplicate/self/symlinked Maven modules must be deduplicated: {maven_matches:?}"
        );
        let node_matches: Vec<_> = res.candidates.iter().filter(|c| c.kind == "node").collect();
        assert_eq!(
            node_matches.len(),
            1,
            "symlink cycle under apps/ must not duplicate Node apps: {node_matches:?}"
        );
    }
}

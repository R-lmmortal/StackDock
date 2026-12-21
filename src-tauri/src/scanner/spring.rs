//! Spring Config, Real Service Name & Port Extraction

use super::*;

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

pub(super) fn detect_spring_port(module_dir: &Path) -> Option<u16> {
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

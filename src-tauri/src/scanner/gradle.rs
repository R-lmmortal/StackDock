//! Gradle Scanner (strict plugin + @SpringBootApplication entry-point verification)

use super::*;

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

pub(super) fn scan_gradle_root(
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
                    runtime_id: None,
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
            runtime_id: None,
        });

        scan_jars_in_dir(&mod_dir, gradle_root, false, candidates, visited_jars);
    }
}

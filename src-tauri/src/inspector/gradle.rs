//! Gradle inter-project dependency parsing and module collection for Gradle services.

use super::*;

fn camel_to_kebab(input: &str) -> String {
    let mut out = String::new();
    for (i, ch) in input.chars().enumerate() {
        if ch.is_ascii_uppercase() {
            if i > 0 {
                out.push('-');
            }
            out.push(ch.to_ascii_lowercase());
        } else {
            out.push(ch);
        }
    }
    out
}

pub(crate) fn parse_gradle_project_deps(
    clean_build: &str,
    known_ids: &HashSet<String>,
    known_by_leaf: &HashMap<String, String>,
) -> Vec<(String, String)> {
    static RE_PROJ: OnceLock<Regex> = OnceLock::new();
    static RE_TYPESAFE: OnceLock<Regex> = OnceLock::new();
    let re_proj = RE_PROJ.get_or_init(|| {
        Regex::new(
            r#"(runtimeOnly|implementation|api|compileOnly|testImplementation)?\s*\(?\s*project\s*\(\s*(?:path\s*[:=]\s*)?['"]([^'"]+)['"]"#,
        )
        .unwrap()
    });
    let re_typesafe = RE_TYPESAFE.get_or_init(|| {
        Regex::new(
            r#"(runtimeOnly|implementation|api|compileOnly)?\s*\(?\s*projects\.([A-Za-z0-9_.]+)"#,
        )
        .unwrap()
    });

    let mut out: Vec<(String, String)> = Vec::new();
    let mut seen: HashSet<String> = HashSet::new();

    for cap in re_proj.captures_iter(clean_build) {
        let cfg = cap.get(1).map(|m| m.as_str()).unwrap_or("");
        if cfg == "testImplementation" {
            continue;
        }
        let raw_target = cap[2].trim();
        let normalized = if raw_target.starts_with(':') {
            raw_target.to_string()
        } else {
            format!(":{raw_target}")
        };
        let resolved = if known_ids.contains(&normalized) {
            Some(normalized)
        } else {
            let leaf = raw_target.rsplit(':').next().unwrap_or(raw_target);
            known_by_leaf.get(&leaf.to_ascii_lowercase()).cloned()
        };
        if let Some(target_id) = resolved {
            if seen.insert(target_id.clone()) {
                let scope = if cfg == "runtimeOnly" {
                    "runtime"
                } else {
                    "compile"
                };
                out.push((target_id, scope.to_string()));
            }
        }
    }

    for cap in re_typesafe.captures_iter(clean_build) {
        let cfg = cap.get(1).map(|m| m.as_str()).unwrap_or("");
        let accessor = cap[2].trim();
        let kebab_path = accessor
            .split('.')
            .map(camel_to_kebab)
            .collect::<Vec<_>>()
            .join(":");
        let candidate = format!(":{kebab_path}");
        let resolved = if known_ids.contains(&candidate) {
            Some(candidate)
        } else {
            let leaf = kebab_path.rsplit(':').next().unwrap_or(&kebab_path);
            known_by_leaf.get(&leaf.to_ascii_lowercase()).cloned()
        };
        if let Some(target_id) = resolved {
            if seen.insert(target_id.clone()) {
                let scope = if cfg == "runtimeOnly" {
                    "runtime"
                } else {
                    "compile"
                };
                out.push((target_id, scope.to_string()));
            }
        }
    }

    out
}

/// Collects modules for a Gradle (multi-)project service. Returns the build tool label.
pub(super) fn collect_gradle(ctx: &InspectCtx<'_>, out: &mut Collected) -> String {
    let service = ctx.service;
    let svc_root = &ctx.svc_root;
    let tree_root = &ctx.tree_root;
    let started_at = ctx.started_at;
    let Collected {
        modules,
        edges,
        build_texts,
        detected_app_name,
        name_source,
        main_class,
        main_class_file,
        context_path,
        active_profiles,
        config_files,
        current_module_dir,
    } = out;

    let has_wrapper = svc_root.join("gradlew.bat").is_file() || svc_root.join("gradlew").is_file();
    let settings_content = fs::read_to_string(svc_root.join("settings.gradle.kts"))
        .or_else(|_| fs::read_to_string(svc_root.join("settings.gradle")))
        .ok();
    let root_proj_name = settings_content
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

    let build_tool_label: String = if !includes.is_empty() {
        if has_wrapper {
            "Gradle Multi-Project (Wrapper)".into()
        } else {
            "Gradle Multi-Project".into()
        }
    } else if has_wrapper {
        "Gradle (Wrapper)".into()
    } else {
        "Gradle".into()
    };

    let current_mod_spec = if service.module_name.trim().is_empty() {
        String::new()
    } else if service.module_name.starts_with(':') {
        service.module_name.trim().to_string()
    } else {
        format!(":{}", service.module_name.trim())
    };

    if !includes.is_empty() {
        let mut known_ids: HashSet<String> = HashSet::new();
        let mut known_by_leaf: HashMap<String, String> = HashMap::new();
        let sibling_names: Vec<String> = includes
            .iter()
            .map(|s| s.rsplit(':').next().unwrap_or(s).to_string())
            .collect();

        for mod_spec in &includes {
            known_ids.insert(mod_spec.clone());
            let leaf = mod_spec.rsplit(':').next().unwrap_or(mod_spec);
            known_by_leaf.insert(leaf.to_ascii_lowercase(), mod_spec.clone());
        }

        if let Some(root_build) = read_gradle_build_file(svc_root) {
            build_texts.push(("build.gradle".into(), root_build));
        }

        for mod_spec in &includes {
            let rel = custom_dirs
                .get(mod_spec)
                .cloned()
                .unwrap_or_else(|| mod_spec.trim_start_matches(':').replace(':', "/"));
            let mod_dir = svc_root.join(&rel);
            if !mod_dir.is_dir() {
                continue;
            }
            let mod_leaf = mod_spec
                .rsplit(':')
                .next()
                .filter(|s| !s.is_empty())
                .unwrap_or(&rel)
                .to_string();
            let is_current = !current_mod_spec.is_empty()
                && (mod_spec.eq_ignore_ascii_case(&current_mod_spec)
                    || mod_leaf.eq_ignore_ascii_case(service.module_name.trim_start_matches(':')));

            let raw_build = read_gradle_build_file(&mod_dir).unwrap_or_default();
            let clean_build = strip_gradle_comments(&raw_build);
            if !raw_build.is_empty() {
                build_texts.push((format!("{rel}/build.gradle"), raw_build));
            }

            let entry = find_java_main_entry(&mod_dir);
            let spring_meta = inspect_spring_config(&mod_dir);
            let is_runnable = entry.as_ref().map(|e| e.is_spring_boot).unwrap_or(false)
                || (gradle_has_boot_plugin(&clean_build)
                    && !gradle_boot_jar_disabled(&clean_build)
                    && (entry.is_some() || !spring_meta.config_files.is_empty()))
                || (gradle_has_application_plugin(&clean_build) && entry.is_some());

            let (role, role_label) = classify_module_role(&mod_leaf, is_runnable, false);
            let (source_files, modified_after_start, latest_mtime) =
                scan_module_source_stats(&mod_dir, started_at);
            let deps = parse_gradle_project_deps(&clean_build, &known_ids, &known_by_leaf);
            let depends_on: Vec<String> = deps
                .iter()
                .filter(|(target, _)| target != mod_spec)
                .map(|(target, _)| target.clone())
                .collect();
            for (target, scope) in deps {
                if target != *mod_spec {
                    edges.push(ModuleEdge {
                        from: mod_spec.clone(),
                        to: target,
                        scope,
                    });
                }
            }

            if is_current {
                *current_module_dir = mod_dir.clone();
                let archive_name = parse_gradle_archive_base_name(&clean_build);
                let (real_name, src) = resolve_real_java_service_name(
                    &mod_leaf,
                    &spring_meta,
                    archive_name.as_deref(),
                    entry.as_ref(),
                    root_proj_name.as_deref(),
                    svc_root.file_name().and_then(|s| s.to_str()),
                    &sibling_names,
                );
                *detected_app_name = Some(real_name);
                *name_source = Some(src.to_string());
                if let Some(ref ep) = entry {
                    *main_class = Some(ep.full_class_name.clone());
                    *main_class_file = Some(format!("{rel}/{}", ep.file_rel_path));
                }
                *context_path = spring_meta.context_path.clone();
                *active_profiles = spring_meta.active_profiles.clone();
                *config_files = spring_meta.config_files.clone();
            }

            modules.push(ModuleNode {
                id: mod_spec.clone(),
                name: mod_leaf,
                rel_path: rel_display(&mod_dir, tree_root),
                abs_path: display_path(&mod_dir),
                role: role.into(),
                role_label: role_label.into(),
                is_current,
                is_runnable,
                main_class: entry.map(|e| e.full_class_name),
                source_files,
                has_build_output: has_module_build_output(&mod_dir),
                modified_after_start,
                last_modified_at: latest_mtime.map(system_time_to_iso),
                depends_on,
            });
        }
    } else {
        // Single-module Gradle
        *current_module_dir = svc_root.clone();
        let raw_build = read_gradle_build_file(svc_root).unwrap_or_default();
        let clean_build = strip_gradle_comments(&raw_build);
        if !raw_build.is_empty() {
            build_texts.push(("build.gradle".into(), raw_build));
        }
        let entry = find_java_main_entry(svc_root);
        let spring_meta = inspect_spring_config(svc_root);
        let raw_name = root_proj_name
            .as_deref()
            .or_else(|| svc_root.file_name().and_then(|s| s.to_str()))
            .unwrap_or(&service.name);
        let archive_name = parse_gradle_archive_base_name(&clean_build);
        let (real_name, src) = resolve_real_java_service_name(
            raw_name,
            &spring_meta,
            archive_name.as_deref(),
            entry.as_ref(),
            root_proj_name.as_deref(),
            svc_root.file_name().and_then(|s| s.to_str()),
            &[],
        );
        *detected_app_name = Some(real_name);
        *name_source = Some(src.to_string());
        if let Some(ref ep) = entry {
            *main_class = Some(ep.full_class_name.clone());
            *main_class_file = Some(ep.file_rel_path.clone());
        }
        *context_path = spring_meta.context_path;
        *active_profiles = spring_meta.active_profiles;
        *config_files = spring_meta.config_files;
        let (source_files, modified_after_start, latest_mtime) =
            scan_module_source_stats(svc_root, started_at);
        modules.push(ModuleNode {
            id: raw_name.to_string(),
            name: raw_name.to_string(),
            rel_path: rel_display(svc_root, tree_root),
            abs_path: display_path(svc_root),
            role: "entry".into(),
            role_label: crate::i18n::tr("启动入口", "Entrypoint").into(),
            is_current: true,
            is_runnable: true,
            main_class: main_class.clone(),
            source_files,
            has_build_output: has_module_build_output(svc_root),
            modified_after_start,
            last_modified_at: latest_mtime.map(system_time_to_iso),
            depends_on: Vec::new(),
        });
    }
    build_tool_label
}

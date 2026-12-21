//! Module collection for Maven services.

use super::*;

/// Collects modules for a Maven (multi-)module service. Returns the build tool label.
pub(super) fn collect_maven(ctx: &InspectCtx<'_>, out: &mut Collected) -> String {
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

    let has_wrapper = svc_root.join("mvnw.cmd").is_file() || svc_root.join("mvnw").is_file();
    let root_xml = fs::read_to_string(svc_root.join("pom.xml")).unwrap_or_default();
    let root_pom = parse_pom_xml(&root_xml);
    if !root_xml.is_empty() {
        build_texts.push(("pom.xml".into(), root_xml));
    }
    let build_tool_label: String = if !root_pom.modules.is_empty() {
        if has_wrapper {
            "Maven Multi-Module (Wrapper)".into()
        } else {
            "Maven Multi-Module".into()
        }
    } else if has_wrapper {
        "Maven (Wrapper)".into()
    } else {
        "Maven".into()
    };

    if !root_pom.modules.is_empty() {
        let mut leaf_modules: Vec<(String, PathBuf, ParsedPom)> = Vec::new();
        for m1 in &root_pom.modules {
            let dir1 = svc_root.join(m1);
            if !dir1.is_dir() {
                continue;
            }
            let Ok(xml1) = fs::read_to_string(dir1.join("pom.xml")) else {
                continue;
            };
            let pom1 = parse_pom_xml(&xml1);
            build_texts.push((format!("{m1}/pom.xml"), xml1));
            if !pom1.modules.is_empty() {
                for m2 in &pom1.modules {
                    let dir2 = dir1.join(m2);
                    if !dir2.is_dir() {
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
                    build_texts.push((format!("{rel}/pom.xml"), xml2));
                    leaf_modules.push((rel, dir2, pom2));
                }
            } else {
                leaf_modules.push((m1.clone(), dir1, pom1));
            }
        }

        let mut artifact_to_id: HashMap<String, String> = HashMap::new();
        let sibling_names: Vec<String> = leaf_modules
            .iter()
            .map(|(rel, dir, pom)| {
                let art = pom.artifact_id.clone().unwrap_or_else(|| {
                    dir.file_name()
                        .and_then(|s| s.to_str())
                        .unwrap_or(rel)
                        .to_string()
                });
                artifact_to_id.insert(art.to_ascii_lowercase(), rel.clone());
                art
            })
            .collect();

        for (rel, mod_dir, pom) in leaf_modules {
            let art_name = pom.artifact_id.clone().unwrap_or_else(|| {
                mod_dir
                    .file_name()
                    .and_then(|s| s.to_str())
                    .unwrap_or(&rel)
                    .to_string()
            });
            let is_current = !service.module_name.trim().is_empty()
                && (rel.eq_ignore_ascii_case(service.module_name.trim())
                    || art_name.eq_ignore_ascii_case(service.module_name.trim()));
            let entry = find_java_main_entry(&mod_dir);
            let spring_meta = inspect_spring_config(&mod_dir);
            let is_runnable = entry.as_ref().map(|e| e.is_spring_boot).unwrap_or(false)
                || (pom.has_spring_boot_plugin_active
                    && (entry.is_some() || !spring_meta.config_files.is_empty()));
            let (role, role_label) = classify_module_role(&art_name, is_runnable, false);
            let (source_files, modified_after_start, latest_mtime) =
                scan_module_source_stats(&mod_dir, started_at);

            let mut depends_on = Vec::new();
            for dep_art in &pom.dependency_artifact_ids {
                if let Some(target_rel) = artifact_to_id.get(&dep_art.to_ascii_lowercase()) {
                    if target_rel != &rel && !depends_on.contains(target_rel) {
                        depends_on.push(target_rel.clone());
                        edges.push(ModuleEdge {
                            from: rel.clone(),
                            to: target_rel.clone(),
                            scope: "compile".into(),
                        });
                    }
                }
            }

            if is_current {
                *current_module_dir = mod_dir.clone();
                let (real_name, src) = resolve_real_java_service_name(
                    &art_name,
                    &spring_meta,
                    pom.final_name.as_deref(),
                    entry.as_ref(),
                    root_pom.artifact_id.as_deref(),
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
                id: rel.clone(),
                name: art_name,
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
        // Single-module Maven
        *current_module_dir = svc_root.clone();
        let entry = find_java_main_entry(svc_root);
        let spring_meta = inspect_spring_config(svc_root);
        let raw_name = root_pom
            .artifact_id
            .as_deref()
            .or_else(|| svc_root.file_name().and_then(|s| s.to_str()))
            .unwrap_or(&service.name);
        let (real_name, src) = resolve_real_java_service_name(
            raw_name,
            &spring_meta,
            root_pom.final_name.as_deref(),
            entry.as_ref(),
            root_pom.artifact_id.as_deref(),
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

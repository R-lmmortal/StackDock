//! Building a bundle from the database and writing it to disk.

use super::*;

fn unique_service_key(name: &str, used: &mut HashSet<String>) -> String {
    let base = name.trim();
    let base = if base.is_empty() { "service" } else { base };
    if used.insert(base.to_string()) {
        return base.to_string();
    }
    let mut idx = 2usize;
    loop {
        let candidate = format!("{base}-{idx}");
        if used.insert(candidate.clone()) {
            return candidate;
        }
        idx += 1;
    }
}

pub fn build_project_bundle(
    db: &Database,
    project_id: &str,
    redact_sensitive: bool,
) -> AppResult<(ProjectBundle, Vec<String>, Vec<String>)> {
    let project = db.get_project(project_id)?.ok_or_else(|| {
        AppError::NotFound(crate::i18n::tr("项目不存在", "Project does not exist").into())
    })?;
    let services = db.list_services(Some(project_id))?;
    let flow = Workflow::load(db, project_id)?;
    let toolchains: HashMap<String, Toolchain> = db
        .list_toolchains(None)?
        .into_iter()
        .map(|t| (t.id.clone(), t))
        .collect();

    let mut redacted_keys = Vec::new();
    let mut warnings = Vec::new();
    let mut used_keys = HashSet::new();
    let mut id_to_key: HashMap<String, String> = HashMap::new();
    let mut bundle_services = Vec::with_capacity(services.len());

    for svc in &services {
        let key = unique_service_key(&svc.name, &mut used_keys);
        id_to_key.insert(svc.id.clone(), key.clone());

        let root_rel = match relativize_path(&project.root_dir, &svc.root_dir) {
            Some(r) => r,
            None => {
                if !project.root_dir.trim().is_empty() {
                    warnings.push(crate::tf!(
                        "服务「{}」的根目录不在项目根目录下，已重置为项目根目录，导入后请核对路径",
                        "Service \"{}\" root_dir is outside the project root; reset to \".\" in bundle",
                        svc.name
                    ));
                }
                ".".into()
            }
        };
        let working_rel = match relativize_path(&project.root_dir, &svc.working_dir) {
            Some(r) => r,
            None => {
                if !project.root_dir.trim().is_empty() {
                    warnings.push(crate::tf!(
                        "服务「{}」的工作目录不在项目根目录下，已重置为项目根目录，导入后请核对路径",
                        "Service \"{}\" working_dir is outside the project root; reset to \".\" in bundle",
                        svc.name
                    ));
                }
                ".".into()
            }
        };

        let raw_env = parse_env_json_map(&svc.env_json);
        let env = sanitize_env_map(
            &svc.name,
            &raw_env,
            redact_sensitive,
            &mut redacted_keys,
            &mut warnings,
        );

        bundle_services.push(BundleService {
            key,
            name: svc.name.clone(),
            kind: svc.kind.clone(),
            root_rel,
            working_rel,
            module_name: svc.module_name.clone(),
            command: svc.command.clone(),
            pre_command: svc.pre_command.clone(),
            jdk: make_toolchain_hint(svc.jdk_id.as_deref(), &toolchains),
            runtime: make_toolchain_hint(svc.runtime_id.as_deref(), &toolchains),
            jvm_args: svc.jvm_args.clone(),
            spring_profile: svc.spring_profile.clone(),
            env,
            expected_port: svc.expected_port,
            auto_start_order: svc.auto_start_order,
            auto_build_before_start: svc.auto_build_before_start,
            sort_order: svc.sort_order,
        });
    }

    let remap_ids = |ids: &[String]| -> Vec<String> {
        ids.iter()
            .filter_map(|id| id_to_key.get(id).cloned())
            .collect()
    };

    let mut sets = BTreeMap::new();
    for (name, ids) in &flow.sets {
        let mapped = remap_ids(ids);
        if !mapped.is_empty() {
            sets.insert(name.clone(), mapped);
        }
    }
    let mut requires = BTreeMap::new();
    for (sid, deps) in &flow.requires {
        if let Some(sk) = id_to_key.get(sid) {
            let mapped = remap_ids(deps);
            if !mapped.is_empty() {
                requires.insert(sk.clone(), mapped);
            }
        }
    }
    let external = remap_ids(&flow.external);
    let mut retries = BTreeMap::new();
    for (sid, count) in &flow.retries {
        if *count > 0 {
            if let Some(sk) = id_to_key.get(sid) {
                retries.insert(sk.clone(), *count);
            }
        }
    }
    let mut probes = BTreeMap::new();
    for (sid, probe) in &flow.probes {
        if !probe.is_empty() {
            if let Some(sk) = id_to_key.get(sid) {
                probes.insert(sk.clone(), probe.normalized());
            }
        }
    }
    let mut environments = BTreeMap::new();
    for (env_name, vars) in &flow.environments {
        let clean = sanitize_env_map(
            &format!("env:{env_name}"),
            vars,
            redact_sensitive,
            &mut redacted_keys,
            &mut warnings,
        );
        environments.insert(env_name.clone(), clean);
    }

    let bundle = ProjectBundle {
        schema_version: BUNDLE_SCHEMA_VERSION,
        exported_at: utc_now_iso(),
        app_version: env!("CARGO_PKG_VERSION").to_string(),
        project: BundleProject {
            name: project.name,
            wait_for_port_ready: project.wait_for_port_ready,
            notes: project.notes,
            default_jdk: make_toolchain_hint(project.default_jdk_id.as_deref(), &toolchains),
            default_maven: make_toolchain_hint(project.default_maven_id.as_deref(), &toolchains),
            default_gradle: make_toolchain_hint(project.default_gradle_id.as_deref(), &toolchains),
            default_node: make_toolchain_hint(project.default_node_id.as_deref(), &toolchains),
            default_python: make_toolchain_hint(project.default_python_id.as_deref(), &toolchains),
            default_go: make_toolchain_hint(project.default_go_id.as_deref(), &toolchains),
        },
        services: bundle_services,
        workflow: BundleWorkflow {
            sets,
            requires,
            external,
            environments,
            active: flow.active,
            retries,
            probes,
        },
    };

    Ok((bundle, redacted_keys, warnings))
}

pub fn export_project_bundle(
    db: &Database,
    project_id: &str,
    target_path: &Path,
    redact_sensitive: bool,
) -> AppResult<BundleExportReport> {
    let (bundle, redacted_keys, warnings) = build_project_bundle(db, project_id, redact_sensitive)?;
    let serialized = serde_json::to_string_pretty(&bundle)?;
    if let Some(parent) = target_path.parent() {
        if !parent.as_os_str().is_empty() {
            fs::create_dir_all(parent).map_err(|e| {
                AppError::Internal(crate::tf!(
                    "创建导出目录失败：{e}",
                    "Failed to create export directory: {e}"
                ))
            })?;
        }
    }
    fs::write(target_path, serialized).map_err(|e| {
        AppError::Internal(crate::tf!(
            "写入配置包失败：{e}",
            "Failed to write bundle file: {e}"
        ))
    })?;
    Ok(BundleExportReport {
        path: target_path.to_string_lossy().to_string(),
        service_count: bundle.services.len(),
        set_count: bundle.workflow.sets.len(),
        env_count: bundle.workflow.environments.len(),
        redacted_keys,
        warnings,
    })
}

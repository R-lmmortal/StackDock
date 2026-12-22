//! Reading, validating, previewing and importing a bundle.

use super::*;

fn read_bundle_file(source_path: &Path) -> AppResult<ProjectBundle> {
    let meta = fs::metadata(source_path).map_err(|e| {
        AppError::NotFound(crate::tf!(
            "无法读取配置包文件：{e}",
            "Cannot read bundle file: {e}"
        ))
    })?;
    if !meta.is_file() {
        return Err(AppError::BadRequest(
            crate::i18n::tr(
                "请选择有效的配置包文件",
                "Please select a valid bundle file",
            )
            .into(),
        ));
    }
    if meta.len() > MAX_BUNDLE_FILE_BYTES {
        return Err(AppError::BadRequest(
            crate::i18n::tr(
                "配置包文件超过 4 MiB 上限",
                "Bundle file exceeds the 4 MiB limit",
            )
            .into(),
        ));
    }
    let text = fs::read_to_string(source_path).map_err(|e| {
        AppError::BadRequest(crate::tf!(
            "读取配置包失败：{e}",
            "Failed to read bundle file: {e}"
        ))
    })?;
    let bundle: ProjectBundle = serde_json::from_str(&text).map_err(|e| {
        AppError::BadRequest(crate::tf!(
            "配置包 JSON 格式无效：{e}",
            "Invalid bundle JSON: {e}"
        ))
    })?;
    validate_bundle_structure(&bundle)?;
    Ok(bundle)
}

fn validate_bundle_structure(bundle: &ProjectBundle) -> AppResult<()> {
    if bundle.schema_version != BUNDLE_SCHEMA_VERSION {
        return Err(AppError::BadRequest(crate::tf!(
            "不支持的配置包版本：v{}（当前仅支持 v{BUNDLE_SCHEMA_VERSION}）",
            "Unsupported bundle schema version: v{} (expected v{BUNDLE_SCHEMA_VERSION})",
            bundle.schema_version
        )));
    }
    if bundle.project.name.trim().is_empty() {
        return Err(AppError::BadRequest(
            crate::i18n::tr("配置包缺少项目名称", "Bundle is missing project name").into(),
        ));
    }
    let mut keys = HashSet::new();
    for svc in &bundle.services {
        let k = svc.key.trim();
        if k.is_empty() || !keys.insert(k.to_string()) {
            return Err(AppError::BadRequest(crate::tf!(
                "配置包包含空或重复的服务标识：{}",
                "Bundle contains an empty or duplicate service key: {}",
                svc.key
            )));
        }
        if svc.name.trim().is_empty() || svc.command.trim().is_empty() {
            return Err(AppError::BadRequest(crate::tf!(
                "服务「{}」缺少名称或启动命令",
                "Service \"{}\" is missing a name or command",
                svc.key
            )));
        }
        let kind_norm = svc.kind.trim().to_ascii_lowercase();
        if !SERVICE_KINDS.contains(&kind_norm.as_str()) {
            return Err(AppError::BadRequest(crate::tf!(
                "服务「{}」包含不支持的服务类型：{}",
                "Service \"{}\" has an unsupported service kind: {}",
                svc.key,
                svc.kind
            )));
        }
        if svc.expected_port == Some(0) {
            return Err(AppError::BadRequest(crate::tf!(
                "服务「{}」的预期端口无效（必须为 1-65535）",
                "Service \"{}\" has an invalid expected_port (must be 1-65535)",
                svc.key
            )));
        }
        // Validate relative paths early using a dummy root
        let _ = validate_and_anchor_rel_path(Path::new("."), &svc.root_rel)?;
        let _ = validate_and_anchor_rel_path(Path::new("."), &svc.working_rel)?;
    }
    Ok(())
}

fn collect_missing_secrets(bundle: &ProjectBundle, secrets: &dyn SecretStore) -> Vec<String> {
    let re = secret_ref_regex();
    let mut referenced = BTreeSet::new();
    for svc in &bundle.services {
        for v in svc.env.values() {
            for cap in re.captures_iter(v) {
                referenced.insert(cap[1].to_string());
            }
        }
    }
    for vars in bundle.workflow.environments.values() {
        for v in vars.values() {
            for cap in re.captures_iter(v) {
                referenced.insert(cap[1].to_string());
            }
        }
    }
    referenced
        .into_iter()
        .filter(|k| secrets.get(k).is_none())
        .collect()
}

struct ResolvedToolchains {
    matches: Vec<BundleToolchainMatch>,
    proj_jdk: Option<String>,
    proj_maven: Option<String>,
    proj_gradle: Option<String>,
    proj_node: Option<String>,
    proj_python: Option<String>,
    proj_go: Option<String>,
    svc_jdks: HashMap<String, Option<String>>,
    svc_runtimes: HashMap<String, Option<String>>,
    warnings: Vec<String>,
}

fn resolve_toolchain_matches(
    bundle: &ProjectBundle,
    toolchains: &[Toolchain],
) -> ResolvedToolchains {
    let mut matches = Vec::new();
    let mut warnings = Vec::new();

    let mut resolve_one = |target: String, hint: Option<&BundleToolchainHint>| -> Option<String> {
        let h = hint?;
        let found = match_local_toolchain(h, toolchains);
        let requested = format_hint(h);
        matches.push(BundleToolchainMatch {
            target: target.clone(),
            kind: h.kind.clone(),
            requested: requested.clone(),
            matched_name: found.map(|tc| tc.name.clone()),
        });
        if found.is_none() {
            warnings.push(crate::tf!(
                "本机未找到匹配的 {}「{requested}」（{target}），将回退默认继承",
                "No local {} matched \"{requested}\" ({target}); falling back to default",
                h.kind.to_ascii_uppercase()
            ));
        }
        found.map(|tc| tc.id.clone())
    };

    let proj_jdk = resolve_one("project.jdk".into(), bundle.project.default_jdk.as_ref());
    let proj_maven = resolve_one(
        "project.maven".into(),
        bundle.project.default_maven.as_ref(),
    );
    let proj_gradle = resolve_one(
        "project.gradle".into(),
        bundle.project.default_gradle.as_ref(),
    );
    let proj_node = resolve_one("project.node".into(), bundle.project.default_node.as_ref());
    let proj_python = resolve_one(
        "project.python".into(),
        bundle.project.default_python.as_ref(),
    );
    let proj_go = resolve_one("project.go".into(), bundle.project.default_go.as_ref());

    let mut svc_jdks = HashMap::new();
    let mut svc_runtimes = HashMap::new();
    for svc in &bundle.services {
        let matched = resolve_one(format!("service:{}", svc.name), svc.jdk.as_ref());
        svc_jdks.insert(svc.key.clone(), matched);
        let matched = resolve_one(format!("service:{}", svc.name), svc.runtime.as_ref());
        svc_runtimes.insert(svc.key.clone(), matched);
    }

    ResolvedToolchains {
        matches,
        proj_jdk,
        proj_maven,
        proj_gradle,
        proj_node,
        proj_python,
        proj_go,
        svc_jdks,
        svc_runtimes,
        warnings,
    }
}

pub fn preview_project_bundle(
    db: &Database,
    secrets: &dyn SecretStore,
    source_path: &Path,
) -> AppResult<BundleImportPreview> {
    let bundle = read_bundle_file(source_path)?;
    let toolchains = db.list_toolchains(None)?;
    let resolved = resolve_toolchain_matches(&bundle, &toolchains);
    let missing_secrets = collect_missing_secrets(&bundle, secrets);

    Ok(BundleImportPreview {
        schema_version: bundle.schema_version,
        project_name: bundle.project.name,
        notes: bundle.project.notes,
        service_count: bundle.services.len(),
        set_count: bundle.workflow.sets.len(),
        env_count: bundle.workflow.environments.len(),
        probe_count: bundle.workflow.probes.len(),
        services: bundle
            .services
            .into_iter()
            .map(|s| BundlePreviewService {
                name: s.name,
                kind: s.kind,
                working_rel: if s.working_rel.is_empty() {
                    ".".into()
                } else {
                    s.working_rel
                },
                command: s.command,
                expected_port: s.expected_port,
            })
            .collect(),
        toolchain_matches: resolved.matches,
        missing_secrets,
        warnings: resolved.warnings,
    })
}

pub fn import_project_bundle(
    db: &Database,
    secrets: &dyn SecretStore,
    source_path: &Path,
    target_root_dir: &Path,
    project_name_override: Option<&str>,
) -> AppResult<BundleImportResult> {
    if !target_root_dir.is_dir() {
        return Err(AppError::BadRequest(crate::tf!(
            "目标项目根目录不存在：{}",
            "Target project root directory does not exist: {}",
            target_root_dir.display()
        )));
    }
    let canonical_root =
        fs::canonicalize(target_root_dir).unwrap_or_else(|_| target_root_dir.to_path_buf());
    let root_display = crate::scanner::display_path(&canonical_root);
    let root_path = PathBuf::from(&root_display);

    let bundle = read_bundle_file(source_path)?;
    let toolchains = db.list_toolchains(None)?;
    let resolved = resolve_toolchain_matches(&bundle, &toolchains);
    let mut warnings = resolved.warnings;
    let svc_jdks = resolved.svc_jdks;
    let svc_runtimes = resolved.svc_runtimes;
    let missing_secrets = collect_missing_secrets(&bundle, secrets);

    let project_name = project_name_override
        .map(str::trim)
        .filter(|s| !s.is_empty())
        .unwrap_or(bundle.project.name.trim())
        .to_string();

    let project_in = ProjectCreateIn {
        name: project_name,
        root_dir: root_display,
        default_jdk_id: resolved.proj_jdk,
        default_maven_id: resolved.proj_maven,
        default_gradle_id: resolved.proj_gradle,
        default_node_id: resolved.proj_node,
        default_python_id: resolved.proj_python,
        default_go_id: resolved.proj_go,
        wait_for_port_ready: bundle.project.wait_for_port_ready,
        notes: bundle.project.notes.clone(),
        sort_order: 0,
    };

    let mut ordered_keys = Vec::with_capacity(bundle.services.len());
    let mut service_inputs = Vec::with_capacity(bundle.services.len());
    for svc in &bundle.services {
        let svc_root = validate_and_anchor_rel_path(&root_path, &svc.root_rel)?;
        let svc_work = validate_and_anchor_rel_path(&root_path, &svc.working_rel)?;
        if !svc_work.is_dir() {
            warnings.push(crate::tf!(
                "服务「{}」的工作目录尚不存在：{}",
                "Working directory for \"{}\" does not exist yet: {}",
                svc.name,
                svc_work.display()
            ));
        }
        ordered_keys.push(svc.key.clone());
        service_inputs.push(ServiceCreateIn {
            project_id: String::new(),
            name: svc.name.clone(),
            kind: svc.kind.clone(),
            root_dir: svc_root.to_string_lossy().to_string(),
            working_dir: svc_work.to_string_lossy().to_string(),
            module_name: svc.module_name.clone(),
            command: svc.command.clone(),
            pre_command: svc.pre_command.clone(),
            jdk_id: svc_jdks.get(&svc.key).cloned().flatten(),
            runtime_id: svc_runtimes.get(&svc.key).cloned().flatten(),
            jvm_args: svc.jvm_args.clone(),
            spring_profile: svc.spring_profile.clone(),
            env_json: serde_json::to_string(&svc.env)?,
            expected_port: svc.expected_port,
            auto_start_order: svc.auto_start_order,
            auto_build_before_start: svc.auto_build_before_start,
            sort_order: svc.sort_order,
        });
    }

    let bundle_wf = bundle.workflow;
    let (project, services) =
        db.import_project_bundle_tx(project_in, service_inputs, |_project_id, created_svcs| {
            let key_to_id: HashMap<&str, String> = ordered_keys
                .iter()
                .zip(created_svcs.iter())
                .map(|(k, s)| (k.as_str(), s.id.clone()))
                .collect();

            let remap_list = |keys: &[String]| -> AppResult<Vec<String>> {
                let mut out = Vec::with_capacity(keys.len());
                for k in keys {
                    let id = key_to_id.get(k.as_str()).ok_or_else(|| {
                        AppError::BadRequest(crate::tf!(
                            "配置包编排引用了未知服务：{k}",
                            "Bundle workflow references unknown service: {k}"
                        ))
                    })?;
                    out.push(id.clone());
                }
                Ok(out)
            };

            let mut sets = BTreeMap::new();
            for (name, keys) in &bundle_wf.sets {
                sets.insert(name.clone(), remap_list(keys)?);
            }
            let mut requires = BTreeMap::new();
            for (k, deps) in &bundle_wf.requires {
                let sid = key_to_id.get(k.as_str()).ok_or_else(|| {
                    AppError::BadRequest(crate::tf!(
                        "配置包依赖引用了未知服务：{k}",
                        "Bundle dependency references unknown service: {k}"
                    ))
                })?;
                requires.insert(sid.clone(), remap_list(deps)?);
            }
            let external = remap_list(&bundle_wf.external)?;
            let mut retries = BTreeMap::new();
            for (k, count) in &bundle_wf.retries {
                let sid = key_to_id.get(k.as_str()).ok_or_else(|| {
                    AppError::BadRequest(crate::tf!(
                        "配置包重试规则引用了未知服务：{k}",
                        "Bundle retry rule references unknown service: {k}"
                    ))
                })?;
                retries.insert(sid.clone(), *count);
            }
            let mut probes = BTreeMap::new();
            for (k, probe) in &bundle_wf.probes {
                let sid = key_to_id.get(k.as_str()).ok_or_else(|| {
                    AppError::BadRequest(crate::tf!(
                        "配置包就绪探针引用了未知服务：{k}",
                        "Bundle readiness probe references unknown service: {k}"
                    ))
                })?;
                probes.insert(sid.clone(), probe.normalized());
            }

            let wf = Workflow {
                sets,
                requires,
                external,
                environments: bundle_wf.environments,
                active: bundle_wf.active,
                retries,
                probes,
            }
            .cleaned();
            wf.validate(created_svcs)?;
            let is_empty = wf.sets.is_empty()
                && wf.requires.is_empty()
                && wf.external.is_empty()
                && wf.environments.is_empty()
                && wf.active.is_empty()
                && wf.retries.is_empty()
                && wf.probes.is_empty();
            if is_empty {
                Ok(None)
            } else {
                Ok(Some(serde_json::to_string(&wf)?))
            }
        })?;

    Ok(BundleImportResult {
        project,
        services,
        missing_secrets,
        warnings,
    })
}

use std::collections::{BTreeMap, BTreeSet, HashMap, HashSet};
use std::fs;
use std::path::{Component, Path, PathBuf};

use regex::Regex;
use serde::{Deserialize, Serialize};

use crate::db::{utc_now_iso, Database};
use crate::error::{AppError, AppResult};
use crate::models::{Project, ProjectCreateIn, Service, ServiceCreateIn, Toolchain, SERVICE_KINDS};
use crate::rescan::normalize_compare_path;
use crate::secrets::SecretStore;
use crate::workflow::{ReadinessProbe, Workflow};

pub const BUNDLE_SCHEMA_VERSION: u32 = 1;
const MAX_BUNDLE_FILE_BYTES: u64 = 4 * 1024 * 1024;

#[derive(Debug, Clone, Serialize, Deserialize, PartialEq, Eq)]
pub struct BundleToolchainHint {
    pub kind: String,
    pub name: String,
    #[serde(default)]
    pub version: String,
}

#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct BundleProject {
    pub name: String,
    #[serde(default)]
    pub wait_for_port_ready: bool,
    #[serde(default)]
    pub notes: String,
    #[serde(default)]
    pub default_jdk: Option<BundleToolchainHint>,
    #[serde(default)]
    pub default_maven: Option<BundleToolchainHint>,
    #[serde(default)]
    pub default_gradle: Option<BundleToolchainHint>,
}

#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct BundleService {
    pub key: String,
    pub name: String,
    pub kind: String,
    #[serde(default)]
    pub root_rel: String,
    #[serde(default)]
    pub working_rel: String,
    #[serde(default)]
    pub module_name: String,
    pub command: String,
    #[serde(default)]
    pub pre_command: String,
    #[serde(default)]
    pub jdk: Option<BundleToolchainHint>,
    #[serde(default)]
    pub jvm_args: String,
    #[serde(default)]
    pub spring_profile: String,
    #[serde(default)]
    pub env: BTreeMap<String, String>,
    #[serde(default)]
    pub expected_port: Option<u16>,
    #[serde(default)]
    pub auto_start_order: i64,
    #[serde(default)]
    pub auto_build_before_start: bool,
    #[serde(default)]
    pub sort_order: i64,
}

#[derive(Debug, Clone, Serialize, Deserialize, Default)]
#[serde(default)]
pub struct BundleWorkflow {
    pub sets: BTreeMap<String, Vec<String>>,
    pub requires: BTreeMap<String, Vec<String>>,
    pub external: Vec<String>,
    pub environments: BTreeMap<String, BTreeMap<String, String>>,
    pub active: String,
    pub retries: BTreeMap<String, u8>,
    pub probes: BTreeMap<String, ReadinessProbe>,
}

#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct ProjectBundle {
    pub schema_version: u32,
    pub exported_at: String,
    #[serde(default)]
    pub app_version: String,
    pub project: BundleProject,
    pub services: Vec<BundleService>,
    #[serde(default)]
    pub workflow: BundleWorkflow,
}

#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct BundleExportReport {
    pub path: String,
    pub service_count: usize,
    pub set_count: usize,
    pub env_count: usize,
    pub redacted_keys: Vec<String>,
    pub warnings: Vec<String>,
}

#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct BundleToolchainMatch {
    pub target: String,
    pub kind: String,
    pub requested: String,
    pub matched_name: Option<String>,
}

#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct BundlePreviewService {
    pub name: String,
    pub kind: String,
    pub working_rel: String,
    pub command: String,
    pub expected_port: Option<u16>,
}

#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct BundleImportPreview {
    pub schema_version: u32,
    pub project_name: String,
    pub notes: String,
    pub service_count: usize,
    pub set_count: usize,
    pub env_count: usize,
    pub probe_count: usize,
    pub services: Vec<BundlePreviewService>,
    pub toolchain_matches: Vec<BundleToolchainMatch>,
    pub missing_secrets: Vec<String>,
    pub warnings: Vec<String>,
}

#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct BundleImportResult {
    pub project: Project,
    pub services: Vec<Service>,
    pub missing_secrets: Vec<String>,
    pub warnings: Vec<String>,
}

fn secret_ref_regex() -> &'static Regex {
    static RE: std::sync::LazyLock<Regex> =
        std::sync::LazyLock::new(|| Regex::new(r"\{\{secret:([A-Za-z0-9_.:-]+)\}\}").unwrap());
    &RE
}

fn is_sensitive_env(key: &str, value: &str) -> bool {
    // Ignore only valid references while inspecting the surrounding plaintext.
    // This also keeps the colon in {{secret:KEY}} out of URL userinfo parsing.
    let plaintext = secret_ref_regex().replace_all(value, "");
    let trimmed = plaintext.trim();
    if trimmed.is_empty() {
        return false;
    }
    let upper = key.trim().to_ascii_uppercase();
    const SENSITIVE_PARTS: [&str; 11] = [
        "SECRET",
        "TOKEN",
        "PASSWORD",
        "PASSWD",
        "API_KEY",
        "APIKEY",
        "PRIVATE_KEY",
        "ACCESS_KEY",
        "AUTH_KEY",
        "CREDENTIAL",
        "SIGNING_KEY",
    ];
    if SENSITIVE_PARTS.iter().any(|p| upper.contains(p)) {
        return true;
    }
    // Catch connection URLs containing embedded credentials like mysql://user:pass@host
    // or sensitive query parameters like jdbc:mysql://localhost:3306/db?password=123
    if let Some((_, rest)) = trimmed.split_once("://") {
        let authority = rest.split(['/', '?', '#']).next().unwrap_or("");
        if let Some((userinfo, _)) = authority.split_once('@') {
            if userinfo
                .split_once(':')
                .is_some_and(|(_, password)| !password.is_empty())
            {
                return true;
            }
        }
        if let Some((_, query_part)) = rest.split_once('?') {
            let query = query_part.split('#').next().unwrap_or(query_part);
            for pair in query.split('&') {
                if let Some((param, val)) = pair.split_once('=') {
                    let val = val.trim();
                    if val.is_empty() {
                        continue;
                    }
                    let p = param.trim().to_ascii_lowercase();
                    if matches!(
                        p.as_str(),
                        "password"
                            | "passwd"
                            | "pwd"
                            | "secret"
                            | "token"
                            | "api_key"
                            | "apikey"
                            | "access_token"
                            | "auth"
                    ) {
                        return true;
                    }
                }
            }
        }
    }
    false
}

fn sanitize_env_map(
    scope: &str,
    vars: &BTreeMap<String, String>,
    redact_sensitive: bool,
    redacted_keys: &mut Vec<String>,
    warnings: &mut Vec<String>,
) -> BTreeMap<String, String> {
    let mut out = BTreeMap::new();
    for (k, v) in vars {
        if is_sensitive_env(k, v) {
            let label = format!("{scope}.{k}");
            if redact_sensitive {
                redacted_keys.push(label);
                out.insert(k.clone(), String::new());
            } else {
                warnings.push(crate::tf!(
                    "导出的环境变量 {label} 可能包含明文敏感信息，分享前请核对",
                    "Exported env var {label} may contain a plaintext secret; review before sharing"
                ));
                out.insert(k.clone(), v.clone());
            }
        } else {
            out.insert(k.clone(), v.clone());
        }
    }
    out
}

fn parse_env_json_map(raw: &str) -> BTreeMap<String, String> {
    let Ok(serde_json::Value::Object(map)) = serde_json::from_str::<serde_json::Value>(raw) else {
        return BTreeMap::new();
    };
    let mut out = BTreeMap::new();
    for (k, v) in map {
        let s = match v {
            serde_json::Value::String(s) => s,
            serde_json::Value::Null => String::new(),
            other => other.to_string(),
        };
        out.insert(k, s);
    }
    out
}

fn relativize_path(project_root: &str, target: &str) -> Option<String> {
    let root_norm = normalize_compare_path(project_root);
    let target_norm = normalize_compare_path(target);
    if root_norm.is_empty() || target_norm.is_empty() {
        return None;
    }
    let root_trimmed = root_norm.trim_end_matches('/');
    let target_trimmed = target_norm.trim_end_matches('/');
    if target_trimmed == root_trimmed {
        return Some(".".into());
    }
    let rest = target_trimmed.strip_prefix(root_trimmed)?;
    let rel = rest.strip_prefix('/')?;
    // Recover original casing from raw path suffix when possible (guard UTF-8 char boundary).
    let raw_slash = target.trim().replace('\\', "/");
    let raw_trimmed = raw_slash.trim_end_matches('/');
    if let Some(start) = raw_trimmed.len().checked_sub(rel.len()) {
        if let Some(suffix) = raw_trimmed.get(start..) {
            if suffix.eq_ignore_ascii_case(rel) {
                return Some(suffix.to_string());
            }
        }
    }
    Some(rel.to_string())
}

fn validate_and_anchor_rel_path(target_root: &Path, raw_rel: &str) -> AppResult<PathBuf> {
    let trimmed = raw_rel.trim().replace('\\', "/");
    if trimmed.is_empty() || trimmed == "." {
        return Ok(target_root.to_path_buf());
    }
    let rel_path = Path::new(&trimmed);
    if rel_path.is_absolute() {
        return Err(AppError::BadRequest(crate::tf!(
            "配置包包含非法绝对路径：{raw_rel}",
            "Bundle contains a disallowed absolute path: {raw_rel}"
        )));
    }
    let mut anchored = target_root.to_path_buf();
    for comp in rel_path.components() {
        match comp {
            Component::CurDir => {}
            Component::Normal(seg) => anchored.push(seg),
            Component::ParentDir | Component::RootDir | Component::Prefix(_) => {
                return Err(AppError::BadRequest(crate::tf!(
                    "配置包包含越界相对路径：{raw_rel}",
                    "Bundle contains a path traversal segment: {raw_rel}"
                )));
            }
        }
    }
    Ok(anchored)
}

fn make_toolchain_hint(
    id: Option<&str>,
    toolchains: &HashMap<String, Toolchain>,
) -> Option<BundleToolchainHint> {
    let tc = toolchains.get(id?)?;
    Some(BundleToolchainHint {
        kind: tc.kind.clone(),
        name: tc.name.clone(),
        version: tc.version.clone(),
    })
}

fn major_version(kind: &str, raw: &str) -> Option<u32> {
    let cleaned = raw.trim().trim_start_matches('v').trim_start_matches('V');
    if cleaned.is_empty() {
        return None;
    }
    let parts: Vec<&str> = cleaned
        .split(|c: char| !c.is_ascii_digit())
        .filter(|s| !s.is_empty())
        .collect();
    if parts.is_empty() {
        return None;
    }
    let first = parts[0].parse::<u32>().ok()?;
    if kind == "jdk" && first == 1 {
        return parts.get(1).and_then(|p| p.parse::<u32>().ok());
    }
    Some(first)
}

fn match_local_toolchain<'a>(
    hint: &BundleToolchainHint,
    toolchains: &'a [Toolchain],
) -> Option<&'a Toolchain> {
    let same_kind: Vec<&Toolchain> = toolchains
        .iter()
        .filter(|tc| tc.kind.eq_ignore_ascii_case(&hint.kind))
        .collect();
    if same_kind.is_empty() {
        return None;
    }
    let want_ver = hint.version.trim();
    if !want_ver.is_empty() {
        if let Some(tc) = same_kind
            .iter()
            .find(|tc| tc.version.trim().eq_ignore_ascii_case(want_ver))
        {
            return Some(*tc);
        }
        if let Some(want_major) = major_version(&hint.kind, want_ver) {
            let mut by_major: Vec<&Toolchain> = same_kind
                .iter()
                .copied()
                .filter(|tc| major_version(&tc.kind, &tc.version) == Some(want_major))
                .collect();
            by_major.sort_by_key(|tc| !tc.is_default);
            if let Some(tc) = by_major.first() {
                return Some(*tc);
            }
        }
    }
    let want_name = hint.name.trim();
    if !want_name.is_empty() {
        if let Some(tc) = same_kind
            .iter()
            .find(|tc| tc.name.trim().eq_ignore_ascii_case(want_name))
        {
            return Some(*tc);
        }
    }
    None
}

fn format_hint(hint: &BundleToolchainHint) -> String {
    let ver = hint.version.trim();
    if ver.is_empty() || hint.name.contains(ver) {
        hint.name.clone()
    } else {
        format!("{} ({ver})", hint.name)
    }
}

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
    svc_jdks: HashMap<String, Option<String>>,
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

    let mut svc_jdks = HashMap::new();
    for svc in &bundle.services {
        let matched = resolve_one(format!("service:{}", svc.name), svc.jdk.as_ref());
        svc_jdks.insert(svc.key.clone(), matched);
    }

    ResolvedToolchains {
        matches,
        proj_jdk,
        proj_maven,
        proj_gradle,
        svc_jdks,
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

#[cfg(test)]
mod tests {
    use super::*;
    use crate::models::ToolchainUpsertIn;
    use crate::secrets::InMemorySecretStore;
    use serde_json::json;

    #[test]
    fn mixed_secret_references_do_not_hide_plaintext() {
        let vars = BTreeMap::from([
            (
                "DB_URL".into(),
                "jdbc:mysql://localhost/db?user={{secret:USER}}&password=plain".into(),
            ),
            (
                "AUTH_URL".into(),
                "mysql://{{secret:USER}}:plain@host/db".into(),
            ),
            (
                "MULTI_URL".into(),
                "https://host/?token={{secret:T}}&api_key=plain".into(),
            ),
            ("TOKEN".into(), "{{secret:T}}plain".into()),
            (
                "QUERY".into(),
                "https://host/?password=plain{{secret:P}}".into(),
            ),
            (
                "SAFE_URL".into(),
                "mysql://{{secret:USER}}:{{secret:PW}}@host/db?token={{secret:T}}".into(),
            ),
            ("PASSWORD".into(), "{{secret:PW}}".into()),
        ]);
        let mut redacted = Vec::new();
        let mut warnings = Vec::new();
        let clean = sanitize_env_map("local", &vars, true, &mut redacted, &mut warnings);
        assert_eq!(clean["DB_URL"], "");
        assert!(!clean.values().any(|value| value.contains("plain")));
        assert_eq!(clean["SAFE_URL"], vars["SAFE_URL"]);
        assert_eq!(clean["PASSWORD"], vars["PASSWORD"]);
        assert_eq!(redacted.len(), 5);
        assert!(warnings.is_empty());
        assert_eq!(
            sanitize_env_map("local", &vars, false, &mut vec![], &mut warnings),
            vars
        );
        assert_eq!(warnings.len(), 5);
    }

    #[test]
    fn bundle_export_redacts_secrets_and_roundtrips_into_new_root_with_toolchain_match() {
        let src_dir = tempfile::tempdir().unwrap();
        let web_dir = src_dir.path().join("frontend");
        fs::create_dir_all(&web_dir).unwrap();

        let src_db = Database::open_in_memory().unwrap();
        let jdk21 = src_db
            .upsert_toolchain(ToolchainUpsertIn {
                id: None,
                kind: "jdk".into(),
                name: "Temurin 21".into(),
                version: "21.0.4".into(),
                home_path: r"C:\jdks\temurin-21".into(),
                is_default: Some(true),
            })
            .unwrap();
        let jdk8 = src_db
            .upsert_toolchain(ToolchainUpsertIn {
                id: None,
                kind: "jdk".into(),
                name: "Corretto 8".into(),
                version: "1.8.0_402".into(),
                home_path: r"C:\jdks\corretto-8".into(),
                is_default: Some(false),
            })
            .unwrap();

        let proj = src_db
            .create_project(ProjectCreateIn {
                name: "Commerce".into(),
                root_dir: src_dir.path().to_string_lossy().to_string(),
                default_jdk_id: Some(jdk21.id.clone()),
                default_maven_id: None,
                default_gradle_id: None,
                wait_for_port_ready: true,
                notes: "Local stack".into(),
                sort_order: 0,
            })
            .unwrap();

        let api = src_db
            .create_service(
                serde_json::from_value(json!({
                    "project_id": proj.id,
                    "name": "gateway",
                    "kind": "java_maven",
                    "root_dir": src_dir.path().to_string_lossy(),
                    "working_dir": src_dir.path().to_string_lossy(),
                    "module_name": "gateway",
                    "command": "mvnw.cmd -pl gateway spring-boot:run",
                    "jdk_id": jdk8.id,
                    "expected_port": 8080,
                    "env_json": r#"{"DB_PASSWORD":"super-secret","API_TOKEN":"{{secret:GW_TOKEN}}","REDIS_URL":"redis://:pw123@127.0.0.1:6379","PUBLIC_MODE":"dev"}"#
                }))
                .unwrap(),
            )
            .unwrap();

        let web = src_db
            .create_service(
                serde_json::from_value(json!({
                    "project_id": proj.id,
                    "name": "admin-web",
                    "kind": "node",
                    "root_dir": web_dir.to_string_lossy(),
                    "working_dir": web_dir.to_string_lossy(),
                    "command": "pnpm run dev",
                    "expected_port": 5173
                }))
                .unwrap(),
            )
            .unwrap();

        let mut wf = Workflow::default();
        wf.sets.insert("full".into(), vec![web.id.clone()]);
        wf.requires.insert(web.id.clone(), vec![api.id.clone()]);
        wf.probes.insert(
            api.id.clone(),
            ReadinessProbe {
                http_path: "/actuator/health".into(),
                log_pattern: "Started Gateway".into(),
            },
        );
        wf.environments.insert(
            "local".into(),
            BTreeMap::from([
                ("JWT_SECRET".into(), "plain-jwt".into()),
                ("STRIPE_KEY".into(), "{{secret:STRIPE_SK}}".into()),
                (
                    "DB_URL".into(),
                    "jdbc:mysql://localhost/db?user={{secret:USER}}&password=mixed-plain".into(),
                ),
            ]),
        );
        wf.active = "local".into();
        wf.save(&src_db, &proj.id).unwrap();

        let bundle_file = src_dir.path().join("commerce.stackdock.json");
        let report = export_project_bundle(&src_db, &proj.id, &bundle_file, true).unwrap();
        assert_eq!(report.service_count, 2);
        assert_eq!(report.set_count, 1);
        assert_eq!(report.env_count, 1);
        assert_eq!(report.redacted_keys.len(), 4);

        let raw = fs::read_to_string(&bundle_file).unwrap();
        assert!(!raw.contains("super-secret"));
        assert!(!raw.contains("pw123"));
        assert!(!raw.contains("plain-jwt"));
        assert!(!raw.contains("mixed-plain"));
        assert!(!raw.contains(r"C:\jdks\temurin-21"));
        assert!(raw.contains("{{secret:GW_TOKEN}}"));
        assert!(raw.contains("{{secret:STRIPE_SK}}"));

        // Import into a brand-new machine DB and directory
        let dst_dir = tempfile::tempdir().unwrap();
        fs::create_dir_all(dst_dir.path().join("frontend")).unwrap();
        let dst_db = Database::open_in_memory().unwrap();
        let dst_jdk21 = dst_db
            .upsert_toolchain(ToolchainUpsertIn {
                id: None,
                kind: "jdk".into(),
                name: "Oracle JDK 21".into(),
                version: "21.0.6".into(),
                home_path: r"D:\tools\jdk-21".into(),
                is_default: Some(true),
            })
            .unwrap();
        let dst_secrets = InMemorySecretStore::new();
        dst_secrets.set("GW_TOKEN", "tok-1").unwrap();

        let preview = preview_project_bundle(&dst_db, &dst_secrets, &bundle_file).unwrap();
        assert_eq!(preview.service_count, 2);
        assert_eq!(preview.probe_count, 1);
        assert_eq!(preview.missing_secrets, vec!["STRIPE_SK".to_string()]);
        // JDK 21 matched by major version, JDK 8 unmatched -> 1 warning
        assert!(preview.toolchain_matches.iter().any(
            |m| m.target == "project.jdk" && m.matched_name.as_deref() == Some("Oracle JDK 21")
        ));
        assert!(preview
            .toolchain_matches
            .iter()
            .any(|m| m.target == "service:gateway" && m.matched_name.is_none()));

        let imported = import_project_bundle(
            &dst_db,
            &dst_secrets,
            &bundle_file,
            dst_dir.path(),
            Some("Commerce Copy"),
        )
        .unwrap();
        assert_eq!(imported.project.name, "Commerce Copy");
        assert_eq!(imported.project.default_jdk_id, Some(dst_jdk21.id));
        assert_eq!(imported.services.len(), 2);
        let new_api = imported
            .services
            .iter()
            .find(|s| s.name == "gateway")
            .unwrap();
        let new_web = imported
            .services
            .iter()
            .find(|s| s.name == "admin-web")
            .unwrap();
        assert_ne!(new_api.id, api.id);
        assert_eq!(new_api.jdk_id, None);
        assert!(Path::new(&new_web.working_dir).ends_with("frontend"));

        let dst_wf = Workflow::load(&dst_db, &imported.project.id).unwrap();
        assert_eq!(dst_wf.sets["full"], vec![new_web.id.clone()]);
        assert_eq!(dst_wf.requires[&new_web.id], vec![new_api.id.clone()]);
        assert_eq!(dst_wf.probes[&new_api.id].http_path, "/actuator/health");
        assert_eq!(dst_wf.active, "local");
    }

    #[test]
    fn bundle_import_rejects_path_traversal_and_bad_schema_without_dirtying_db() {
        let dir = tempfile::tempdir().unwrap();
        let db = Database::open_in_memory().unwrap();
        let secrets = InMemorySecretStore::new();

        let bad_ver = dir.path().join("bad-ver.json");
        fs::write(
            &bad_ver,
            r#"{"schema_version":99,"exported_at":"","project":{"name":"x"},"services":[]}"#,
        )
        .unwrap();
        assert!(preview_project_bundle(&db, &secrets, &bad_ver).is_err());

        let traversal = dir.path().join("traversal.json");
        fs::write(
            &traversal,
            r#"{
                "schema_version": 1,
                "exported_at": "",
                "project": {"name": "evil"},
                "services": [{
                    "key": "s1",
                    "name": "s1",
                    "kind": "custom",
                    "root_rel": "..\\outside",
                    "working_rel": ".",
                    "command": "echo hi"
                }]
            }"#,
        )
        .unwrap();
        assert!(import_project_bundle(&db, &secrets, &traversal, dir.path(), None).is_err());
        assert!(db.list_projects().unwrap().is_empty());

        // Preview must fail fast on unsupported service kind or port 0.
        let bad_kind = dir.path().join("bad-kind.json");
        fs::write(
            &bad_kind,
            r#"{
                "schema_version": 1,
                "exported_at": "",
                "project": {"name": "bad"},
                "services": [{
                    "key": "s1",
                    "name": "s1",
                    "kind": "ruby",
                    "root_rel": ".",
                    "working_rel": ".",
                    "command": "bundle exec rails s"
                }]
            }"#,
        )
        .unwrap();
        assert!(preview_project_bundle(&db, &secrets, &bad_kind).is_err());

        let bad_port = dir.path().join("bad-port.json");
        fs::write(
            &bad_port,
            r#"{
                "schema_version": 1,
                "exported_at": "",
                "project": {"name": "bad"},
                "services": [{
                    "key": "s1",
                    "name": "s1",
                    "kind": "custom",
                    "root_rel": ".",
                    "working_rel": ".",
                    "command": "echo hi",
                    "expected_port": 0
                }]
            }"#,
        )
        .unwrap();
        assert!(preview_project_bundle(&db, &secrets, &bad_port).is_err());
    }

    #[test]
    fn relativize_path_handles_multibyte_paths_without_panicking_and_redacts_jdbc_query_passwords()
    {
        // Multi-byte UTF-8 paths where byte-length difference could land mid-character must never panic.
        let tmp = tempfile::tempdir().unwrap();
        let proj = tmp.path().join("项目根");
        let sub = proj.join("前端服务/web");
        fs::create_dir_all(&sub).unwrap();
        let rel = relativize_path(&proj.to_string_lossy(), &sub.to_string_lossy());
        assert_eq!(rel.as_deref(), Some("前端服务/web"));

        #[cfg(unix)]
        {
            use std::os::unix::fs::symlink;
            let short_link = tmp.path().join("中");
            symlink(&proj, &short_link).unwrap();
            let via_link = short_link.join("前端服务/web");
            let rel_link = relativize_path(&proj.to_string_lossy(), &via_link.to_string_lossy());
            assert_eq!(rel_link.as_deref(), Some("前端服务/web"));
        }

        // URL query credentials and authority credentials are redacted, benign URLs are preserved.
        assert!(is_sensitive_env(
            "SPRING_DATASOURCE_URL",
            "jdbc:mysql://127.0.0.1:3306/app?useSSL=false&password=plain123"
        ));
        assert!(is_sensitive_env(
            "MONGO_URI",
            "mongodb+srv://admin:s3cr3t@cluster.local?retryWrites=true"
        ));
        assert!(!is_sensitive_env(
            "SPRING_DATASOURCE_URL",
            "jdbc:mysql://127.0.0.1:3306/app?useSSL=false&password={{secret:DB_PW}}"
        ));
        assert!(!is_sensitive_env(
            "CALLBACK_URL",
            "https://example.com?email=a:b@example.com"
        ));
    }
}

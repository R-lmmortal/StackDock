use std::collections::{HashMap, HashSet};
use std::fs;
use std::path::Path;

use serde::{Deserialize, Serialize};

use crate::db::Database;
use crate::error::{AppError, AppResult};
use crate::models::{ScanResult, ScannedServiceCandidate, Service};
use crate::process::ProcessManager;
use crate::scanner;

#[derive(Debug, Clone, Serialize, Deserialize, PartialEq, Eq)]
pub struct RescanFieldDiff {
    pub field: String,
    pub current: String,
    pub scanned: String,
}

#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct RescanChangedItem {
    pub service_id: String,
    pub service_name: String,
    pub candidate: ScannedServiceCandidate,
    pub diffs: Vec<RescanFieldDiff>,
}

#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct RescanUnchangedItem {
    pub service_id: String,
    pub service_name: String,
    pub candidate: ScannedServiceCandidate,
}

#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct RescanMissingItem {
    pub service_id: String,
    pub service_name: String,
    pub kind: String,
    pub module_name: String,
    pub working_dir: String,
    pub dir_exists: bool,
    pub is_running: bool,
}

#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct ProjectRescanResult {
    pub project_id: String,
    pub project_name: String,
    pub scan_dir: String,
    pub warnings: Vec<String>,
    pub added: Vec<ScannedServiceCandidate>,
    pub changed: Vec<RescanChangedItem>,
    pub unchanged: Vec<RescanUnchangedItem>,
    pub missing: Vec<RescanMissingItem>,
}

pub(crate) fn normalize_compare_path(raw: &str) -> String {
    let trimmed = raw.trim();
    if trimmed.is_empty() {
        return String::new();
    }
    let path = Path::new(trimmed);
    let resolved = fs::canonicalize(path)
        .unwrap_or_else(|_| path.to_path_buf())
        .to_string_lossy()
        .to_string();
    let stripped = resolved.strip_prefix(r"\\?\").unwrap_or(&resolved);
    let mut normalized = stripped.replace('\\', "/");
    while normalized.len() > 1 && normalized.ends_with('/') {
        // Keep drive roots like "c:/" intact if needed, strip trailing slash for comparison
        if normalized.len() == 3 && normalized.as_bytes()[1] == b':' {
            break;
        }
        normalized.pop();
    }
    #[cfg(windows)]
    {
        normalized.to_ascii_lowercase()
    }
    #[cfg(not(windows))]
    {
        normalized
    }
}

fn is_under_dir(child_norm: &str, root_norm: &str) -> bool {
    if child_norm.is_empty() || root_norm.is_empty() {
        return false;
    }
    let root = root_norm.trim_end_matches('/');
    let child = child_norm.trim_end_matches('/');
    child == root
        || child
            .strip_prefix(root)
            .is_some_and(|rest| rest.starts_with('/'))
}

fn normalize_module(raw: &str) -> String {
    raw.trim().replace('\\', "/").to_ascii_lowercase()
}

fn normalize_name(raw: &str) -> String {
    raw.trim().to_ascii_lowercase()
}

fn normalize_command(raw: &str) -> String {
    let collapsed = raw.split_whitespace().collect::<Vec<_>>().join(" ");
    #[cfg(windows)]
    {
        collapsed.to_ascii_lowercase()
    }
    #[cfg(not(windows))]
    {
        collapsed
    }
}

fn compute_diffs(existing: &Service, candidate: &ScannedServiceCandidate) -> Vec<RescanFieldDiff> {
    let mut diffs = Vec::new();
    if existing.command.trim() != candidate.command.trim() {
        diffs.push(RescanFieldDiff {
            field: "command".into(),
            current: existing.command.trim().to_string(),
            scanned: candidate.command.trim().to_string(),
        });
    }
    if !candidate.pre_command.trim().is_empty()
        && existing.pre_command.trim() != candidate.pre_command.trim()
    {
        diffs.push(RescanFieldDiff {
            field: "pre_command".into(),
            current: existing.pre_command.trim().to_string(),
            scanned: candidate.pre_command.trim().to_string(),
        });
    }
    if candidate.expected_port.is_some() && existing.expected_port != candidate.expected_port {
        diffs.push(RescanFieldDiff {
            field: "expected_port".into(),
            current: existing
                .expected_port
                .map(|p| p.to_string())
                .unwrap_or_default(),
            scanned: candidate
                .expected_port
                .map(|p| p.to_string())
                .unwrap_or_default(),
        });
    }
    diffs
}

pub fn diff_project_services(
    project_id: &str,
    project_name: &str,
    scan_dir: &str,
    warnings: Vec<String>,
    existing: &[Service],
    candidates: Vec<ScannedServiceCandidate>,
    running_ids: &HashSet<String>,
) -> ProjectRescanResult {
    let scan_root_norm = normalize_compare_path(scan_dir);
    let existing_dirs: Vec<String> = existing
        .iter()
        .map(|s| normalize_compare_path(&s.working_dir))
        .collect();
    let cand_dirs: Vec<String> = candidates
        .iter()
        .map(|c| normalize_compare_path(&c.working_dir))
        .collect();

    let mut matched_service_for_cand: Vec<Option<usize>> = vec![None; candidates.len()];
    let mut matched_existing: Vec<bool> = vec![false; existing.len()];

    // Pass 1: exact (kind, working_dir, module_name) when module_name is non-empty
    for (ci, cand) in candidates.iter().enumerate() {
        let cm = normalize_module(&cand.module_name);
        if cm.is_empty() {
            continue;
        }
        if let Some((si, _)) = existing.iter().enumerate().find(|(si, svc)| {
            !matched_existing[*si]
                && svc.kind == cand.kind
                && existing_dirs[*si] == cand_dirs[ci]
                && normalize_module(&svc.module_name) == cm
        }) {
            matched_service_for_cand[ci] = Some(si);
            matched_existing[si] = true;
        }
    }

    // Pass 2: (kind, working_dir, name)
    for (ci, cand) in candidates.iter().enumerate() {
        if matched_service_for_cand[ci].is_some() {
            continue;
        }
        let cn = normalize_name(&cand.name);
        if let Some((si, _)) = existing.iter().enumerate().find(|(si, svc)| {
            !matched_existing[*si]
                && svc.kind == cand.kind
                && existing_dirs[*si] == cand_dirs[ci]
                && normalize_name(&svc.name) == cn
        }) {
            matched_service_for_cand[ci] = Some(si);
            matched_existing[si] = true;
        }
    }

    // Pass 3: (kind, working_dir, command) for user-renamed services
    for (ci, cand) in candidates.iter().enumerate() {
        if matched_service_for_cand[ci].is_some() || !cand.module_name.trim().is_empty() {
            continue;
        }
        let cmd = normalize_command(&cand.command);
        if let Some((si, _)) = existing.iter().enumerate().find(|(si, svc)| {
            !matched_existing[*si]
                && svc.kind == cand.kind
                && svc.module_name.trim().is_empty()
                && existing_dirs[*si] == cand_dirs[ci]
                && normalize_command(&svc.command) == cmd
        }) {
            matched_service_for_cand[ci] = Some(si);
            matched_existing[si] = true;
        }
    }

    // Pass 4: sole unmatched 1:1 pair in the same (kind, working_dir) without module_name
    let mut cand_buckets: HashMap<(String, String), Vec<usize>> = HashMap::new();
    for (ci, cand) in candidates.iter().enumerate() {
        if matched_service_for_cand[ci].is_none() && cand.module_name.trim().is_empty() {
            cand_buckets
                .entry((cand.kind.clone(), cand_dirs[ci].clone()))
                .or_default()
                .push(ci);
        }
    }
    let mut exist_buckets: HashMap<(String, String), Vec<usize>> = HashMap::new();
    for (si, svc) in existing.iter().enumerate() {
        if !matched_existing[si] && svc.module_name.trim().is_empty() && svc.kind != "custom" {
            exist_buckets
                .entry((svc.kind.clone(), existing_dirs[si].clone()))
                .or_default()
                .push(si);
        }
    }
    for (key, c_indices) in cand_buckets {
        if c_indices.len() == 1 {
            if let Some(s_indices) = exist_buckets.get(&key) {
                if s_indices.len() == 1 {
                    let ci = c_indices[0];
                    let si = s_indices[0];
                    matched_service_for_cand[ci] = Some(si);
                    matched_existing[si] = true;
                }
            }
        }
    }

    let mut added = Vec::new();
    let mut changed = Vec::new();
    let mut unchanged = Vec::new();

    for (ci, candidate) in candidates.into_iter().enumerate() {
        match matched_service_for_cand[ci] {
            None => added.push(candidate),
            Some(si) => {
                let svc = &existing[si];
                let diffs = compute_diffs(svc, &candidate);
                if diffs.is_empty() {
                    unchanged.push(RescanUnchangedItem {
                        service_id: svc.id.clone(),
                        service_name: svc.name.clone(),
                        candidate,
                    });
                } else {
                    changed.push(RescanChangedItem {
                        service_id: svc.id.clone(),
                        service_name: svc.name.clone(),
                        candidate,
                        diffs,
                    });
                }
            }
        }
    }

    let mut missing = Vec::new();
    for (si, svc) in existing.iter().enumerate() {
        if matched_existing[si] {
            continue;
        }
        let dir_exists = Path::new(&svc.working_dir).is_dir();
        if svc.kind == "custom" && dir_exists {
            continue;
        }
        let root_norm = normalize_compare_path(&svc.root_dir);
        let in_scope = is_under_dir(&existing_dirs[si], &scan_root_norm)
            || is_under_dir(&root_norm, &scan_root_norm);
        if !dir_exists || in_scope {
            missing.push(RescanMissingItem {
                service_id: svc.id.clone(),
                service_name: svc.name.clone(),
                kind: svc.kind.clone(),
                module_name: svc.module_name.clone(),
                working_dir: svc.working_dir.clone(),
                dir_exists,
                is_running: running_ids.contains(&svc.id),
            });
        }
    }

    ProjectRescanResult {
        project_id: project_id.to_string(),
        project_name: project_name.to_string(),
        scan_dir: scan_dir.to_string(),
        warnings,
        added,
        changed,
        unchanged,
        missing,
    }
}

/// Scans a directory and preselects the registered runtimes its projects ask for.
pub fn scan(db: &Database, dir: &Path) -> AppResult<ScanResult> {
    let mut result = scanner::scan_directory(dir)?;
    let toolchains = db.list_toolchains(Some("python"))?;
    for name in crate::toolchain::link_conda_envs(&mut result.candidates, &toolchains) {
        result.warnings.push(crate::tf!(
            "environment.yml 使用的 conda 环境「{name}」尚未登记。创建环境后，在「工具链」中重新探测，再到服务配置中选择",
            "The conda environment \"{name}\" from environment.yml is not registered. Create it, detect toolchains again, then choose it in the service settings"
        ));
    }
    Ok(result)
}

pub fn rescan_project(
    db: &Database,
    processes: &ProcessManager,
    project_id: &str,
    override_dir: Option<&str>,
) -> AppResult<ProjectRescanResult> {
    let project = db.get_project(project_id)?.ok_or_else(|| {
        AppError::NotFound(crate::i18n::tr("项目不存在", "Project does not exist").into())
    })?;
    let target_dir = override_dir
        .map(str::trim)
        .filter(|s| !s.is_empty())
        .unwrap_or_else(|| project.root_dir.trim());
    if target_dir.is_empty() {
        return Err(AppError::BadRequest(
            crate::i18n::tr(
                "该项目尚未配置根目录，请先指定要扫描的目录",
                "This project has no root directory configured; choose a folder to scan",
            )
            .into(),
        ));
    }

    let scan = scan(db, Path::new(target_dir))?;
    let services = db.list_services(Some(project_id))?;
    let running_ids: HashSet<String> = processes
        .get_snapshots()
        .into_iter()
        .filter(|s| matches!(s.status.as_str(), "running" | "starting"))
        .map(|s| s.service_id)
        .collect();

    Ok(diff_project_services(
        &project.id,
        &project.name,
        &scan.root_dir,
        scan.warnings,
        &services,
        scan.candidates,
        &running_ids,
    ))
}

#[cfg(test)]
mod tests {
    use super::*;

    #[allow(clippy::too_many_arguments)]
    fn mk_service(
        id: &str,
        name: &str,
        kind: &str,
        root_dir: &str,
        working_dir: &str,
        module_name: &str,
        command: &str,
        pre_command: &str,
        expected_port: Option<u16>,
    ) -> Service {
        Service {
            id: id.into(),
            project_id: "p1".into(),
            name: name.into(),
            kind: kind.into(),
            root_dir: root_dir.into(),
            working_dir: working_dir.into(),
            module_name: module_name.into(),
            command: command.into(),
            pre_command: pre_command.into(),
            jdk_id: Some("jdk-21".into()),
            runtime_id: None,
            jvm_args: "-Xmx512m".into(),
            spring_profile: "dev".into(),
            env_json: r#"{"FOO":"bar"}"#.into(),
            expected_port,
            auto_start_order: 0,
            auto_build_before_start: false,
            sort_order: 0,
            created_at: String::new(),
            updated_at: String::new(),
        }
    }

    #[allow(clippy::too_many_arguments)]
    fn mk_cand(
        name: &str,
        kind: &str,
        root_dir: &str,
        working_dir: &str,
        module_name: &str,
        command: &str,
        pre_command: &str,
        expected_port: Option<u16>,
    ) -> ScannedServiceCandidate {
        ScannedServiceCandidate {
            name: name.into(),
            kind: kind.into(),
            root_dir: root_dir.into(),
            working_dir: working_dir.into(),
            module_name: module_name.into(),
            command: command.into(),
            pre_command: pre_command.into(),
            expected_port,
            description: String::new(),
            recommended: true,
            runtime_id: None,
        }
    }

    #[test]
    fn rescan_classifies_added_changed_unchanged_missing_and_preserves_custom() {
        let dir = tempfile::tempdir().unwrap();
        let root = dir.path();
        let web_dir = root.join("web");
        let custom_dir = root.join("worker");
        let gone_dir = root.join("removed-app");
        let outside_dir = tempfile::tempdir().unwrap();
        fs::create_dir_all(&web_dir).unwrap();
        fs::create_dir_all(&custom_dir).unwrap();

        let root_s = root.to_string_lossy().to_string();
        let web_s = web_dir.to_string_lossy().to_string();
        let custom_s = custom_dir.to_string_lossy().to_string();
        let gone_s = gone_dir.to_string_lossy().to_string();
        let outside_s = outside_dir.path().to_string_lossy().to_string();

        let existing = vec![
            // Unchanged Maven module (user manually added port 8080 even if scan returns None -> no diff)
            mk_service(
                "s1",
                "gateway",
                "java_maven",
                &root_s,
                &root_s,
                "gateway",
                "mvnw.cmd -pl gateway spring-boot:run",
                "mvnw.cmd -pl gateway -am install -DskipTests",
                Some(8080),
            ),
            // Renamed Node service whose port changed from 5173 -> 5174
            mk_service(
                "s2",
                "管理后台",
                "node",
                &web_s,
                &web_s,
                "",
                "pnpm run dev",
                "",
                Some(5173),
            ),
            // Removed module still under root
            mk_service(
                "s3",
                "legacy-api",
                "java_maven",
                &root_s,
                &root_s,
                "legacy-api",
                "mvnw.cmd -pl legacy-api spring-boot:run",
                "",
                Some(8089),
            ),
            // Deleted directory
            mk_service(
                "s4",
                "removed-web",
                "node",
                &gone_s,
                &gone_s,
                "",
                "npm run dev",
                "",
                Some(3000),
            ),
            // Custom service whose directory still exists -> must NOT be marked missing
            mk_service(
                "s5",
                "redis-proxy",
                "custom",
                &custom_s,
                &custom_s,
                "",
                "my-tool.exe",
                "",
                None,
            ),
            // Service in another existing repo directory -> must NOT be marked missing
            mk_service(
                "s6",
                "other-repo-web",
                "node",
                &outside_s,
                &outside_s,
                "",
                "pnpm run dev",
                "",
                Some(4000),
            ),
        ];

        let candidates = vec![
            mk_cand(
                "gateway",
                "java_maven",
                &root_s,
                &root_s,
                "gateway",
                "mvnw.cmd -pl gateway spring-boot:run",
                "mvnw.cmd -pl gateway -am install -DskipTests",
                None,
            ),
            mk_cand(
                "admin-web",
                "node",
                &web_s,
                &web_s,
                "",
                "pnpm run dev",
                "",
                Some(5174),
            ),
            mk_cand(
                "billing",
                "java_maven",
                &root_s,
                &root_s,
                "billing",
                "mvnw.cmd -pl billing spring-boot:run",
                "mvnw.cmd -pl billing -am install -DskipTests",
                Some(8082),
            ),
        ];

        let mut running = HashSet::new();
        running.insert("s3".to_string());

        let result = diff_project_services(
            "p1",
            "Demo",
            &root_s,
            vec![],
            &existing,
            candidates,
            &running,
        );

        assert_eq!(result.added.len(), 1);
        assert_eq!(result.added[0].name, "billing");

        assert_eq!(result.unchanged.len(), 1);
        assert_eq!(result.unchanged[0].service_id, "s1");

        assert_eq!(result.changed.len(), 1);
        assert_eq!(result.changed[0].service_id, "s2");
        assert_eq!(result.changed[0].diffs.len(), 1);
        assert_eq!(result.changed[0].diffs[0].field, "expected_port");
        assert_eq!(result.changed[0].diffs[0].current, "5173");
        assert_eq!(result.changed[0].diffs[0].scanned, "5174");

        assert_eq!(result.missing.len(), 2);
        let m3 = result
            .missing
            .iter()
            .find(|m| m.service_id == "s3")
            .unwrap();
        assert!(m3.dir_exists);
        assert!(m3.is_running);
        let m4 = result
            .missing
            .iter()
            .find(|m| m.service_id == "s4")
            .unwrap();
        assert!(!m4.dir_exists);
        assert!(!m4.is_running);
    }

    #[test]
    fn rescan_matches_windows_case_and_slash_differences() {
        let dir = tempfile::tempdir().unwrap();
        let root = dir.path().to_string_lossy().to_string();
        let alt_root = if cfg!(windows) {
            root.replace('\\', "/").to_ascii_uppercase()
        } else {
            root.clone()
        };

        let existing = vec![mk_service(
            "s1",
            "api",
            "java_maven",
            &root,
            &root,
            r"services\api",
            "mvnw.cmd -pl services/api spring-boot:run",
            "",
            Some(8080),
        )];
        let candidates = vec![mk_cand(
            "api",
            "java_maven",
            &alt_root,
            &alt_root,
            "services/api",
            "mvnw.cmd -pl services/api spring-boot:run",
            "",
            Some(8080),
        )];

        let res = diff_project_services(
            "p1",
            "Demo",
            &root,
            vec![],
            &existing,
            candidates,
            &HashSet::new(),
        );
        assert!(res.added.is_empty());
        assert!(res.changed.is_empty());
        assert_eq!(res.unchanged.len(), 1);
        assert!(res.missing.is_empty());
    }

    #[test]
    fn scan_preselects_the_conda_environment_a_project_names() {
        let dir = tempfile::tempdir().unwrap();
        let project = |name: &str, env: &str| {
            let app = dir.path().join("work").join(name);
            fs::create_dir_all(&app).unwrap();
            fs::write(
                app.join("main.py"),
                "from fastapi import FastAPI\napp = FastAPI()\n",
            )
            .unwrap();
            fs::write(
                app.join("environment.yml"),
                format!("name: {env} # shared\ndependencies:\n  - python=3.11\n  - fastapi\n"),
            )
            .unwrap();
        };
        project("orders", "shop");
        project("reports", "missing-env");
        let env = dir.path().join("envs").join("shop");
        fs::create_dir_all(env.join("conda-meta")).unwrap();
        let db = Database::open_in_memory().unwrap();
        let saved = db
            .upsert_toolchain(crate::models::ToolchainUpsertIn {
                id: None,
                kind: "python".into(),
                name: "Python 3.11 (Conda: shop)".into(),
                version: "3.11".into(),
                home_path: env.to_string_lossy().into_owned(),
                is_default: None,
            })
            .unwrap();

        let result = scan(&db, &dir.path().join("work")).unwrap();
        let runtime = |name: &str| {
            let found = result.candidates.iter().find(|c| c.name == name);
            found.unwrap().runtime_id.clone()
        };
        assert_eq!(runtime("orders"), Some(saved.id));
        assert_eq!(runtime("reports"), None);
        assert!(result
            .candidates
            .iter()
            .all(|c| c.description.contains("(Conda: ")));
        assert!(result.warnings.iter().any(|w| w.contains("missing-env")));
        assert!(!result.warnings.iter().any(|w| w.contains("shop")));
    }
}

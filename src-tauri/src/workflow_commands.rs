use crate::{
    error::{AppError, AppResult},
    i18n::tr,
    models::{Project, Service, Toolchain},
    process::Batch,
    state::AppState,
    tf,
    workflow::Workflow,
};
use std::collections::{HashMap, HashSet};
use std::path::Path;
use std::sync::Arc;
use tauri::{AppHandle, State};

#[tauri::command]
pub fn get_workflow(state: State<'_, Arc<AppState>>, project: String) -> AppResult<Workflow> {
    Workflow::load(&state.db, &project)
}

#[tauri::command]
pub fn save_workflow(
    app: AppHandle,
    state: State<'_, Arc<AppState>>,
    project: String,
    workflow: Workflow,
) -> AppResult<()> {
    workflow.save(&state.db, &project)?;
    crate::tray::refresh_menu(&app, &state);
    state.db.record_activity(
        "info",
        "project",
        tr(
            "已更新启动集合、依赖和环境",
            "Updated launch sets, dependencies, and environments",
        ),
    );
    state.emit("state-changed", serde_json::json!({"kind":"workflow"}));
    Ok(())
}

#[tauri::command]
pub async fn run_set(
    state: State<'_, Arc<AppState>>,
    project: String,
    name: String,
    action: String,
) -> AppResult<()> {
    execute(&state, &project, (&name, &action)).await
}

pub async fn execute(
    state: &Arc<AppState>,
    project: &str,
    (name, action): (&str, &str),
) -> AppResult<()> {
    let flow = Workflow::load(&state.db, project)?;
    let ids = flow.sets.get(name).ok_or_else(|| {
        AppError::NotFound(tr("此启动集合已删除", "This launch set no longer exists").into())
    })?;
    if matches!(action, "stop" | "restart") {
        state
            .processes
            .stop_subset(&state.db, project, Some(ids))
            .await?;
        if action == "stop" {
            return Ok(());
        }
    }
    if !matches!(action, "start" | "restart") {
        return Err(AppError::BadRequest(
            tr("未知操作", "Unknown action").into(),
        ));
    }
    state
        .processes
        .start_batch(Batch {
            db: &state.db,
            secrets: &state.secrets,
            project,
            subset: Some(ids),
            wait: None,
            emit_failure: false,
        })
        .await?;
    Ok(())
}

fn available(dir: &Path, name: &str) -> bool {
    let mut paths = vec![dir.to_path_buf()];
    if let Some(value) = std::env::var_os("PATH") {
        paths.extend(std::env::split_paths(&value));
    }
    paths.iter().any(|p| {
        ["", ".exe", ".cmd", ".bat"]
            .iter()
            .any(|ext| p.join(format!("{name}{ext}")).is_file())
    })
}

fn first_shell_token(command: &str) -> &str {
    let trimmed = command.trim_start();
    if let Some(quote) = trimmed.chars().next().filter(|&c| c == '"' || c == '\'') {
        let rest = &trimmed[quote.len_utf8()..];
        if let Some(end) = rest.find(quote) {
            return &rest[..end];
        }
    }
    trimmed.split_whitespace().next().unwrap_or("")
}

fn check_tools(svc: &Service, project: &Project, tools: &[Toolchain], issues: &mut Vec<String>) {
    let dir = Path::new(&svc.working_dir);
    if svc.kind.starts_with("java_") {
        let jdk = crate::toolchain::resolve_effective_jdk(svc, Some(project), tools).toolchain;
        let found = jdk
            .map(|tc| {
                Path::new(&tc.home_path)
                    .join("bin")
                    .join(if cfg!(windows) { "java.exe" } else { "java" })
                    .is_file()
            })
            .unwrap_or_else(|| available(dir, "java"));
        if !found {
            issues.push(
                tr(
                    "JDK 路径无效或系统找不到 java",
                    "Invalid JDK path or java executable not found",
                )
                .into(),
            );
        }
    }
    let (kind, cmd) = match svc.kind.as_str() {
        "java_gradle" => ("gradle", "gradle"),
        "java_maven" => ("maven", "mvn"),
        "node" => ("node", "node"),
        "python" => ("python", "python"),
        // `air` compiles through the go command. A prebuilt binary or script does not need it.
        "go" if matches!(first_shell_token(&svc.command), "go" | "go.exe" | "air") => ("go", "go"),
        _ => return,
    };
    let selected = crate::toolchain::resolve_build_toolchain(kind, Some(project), tools).toolchain;
    let first = first_shell_token(&svc.command);
    if first.contains("mvnw") || first.contains("gradlew") {
        let wrapper_path = Path::new(first);
        let exists = if wrapper_path.is_absolute() {
            wrapper_path.is_file()
        } else {
            dir.join(wrapper_path).is_file()
        };
        if !exists {
            issues.push(tf!("项目缺少 {first}", "Missing wrapper script {first}"));
        }
    } else if kind == "python" {
        let local_venv = crate::toolchain::find_local_python_venv(dir, Path::new(&svc.root_dir));
        let has_venv = local_venv.is_some();
        let has_tc = selected.as_ref().is_some_and(|t| {
            crate::toolchain::python_executable_in_dir(Path::new(&t.home_path)).is_some()
        });
        let runner_in_env = |name: &str| {
            available(dir, name)
                || local_venv.as_ref().is_some_and(|venv| {
                    available(&venv.join("bin"), name)
                        || available(&venv.join("Scripts"), name)
                        || available(venv, name)
                })
                || selected.as_ref().is_some_and(|t| {
                    let home = Path::new(&t.home_path);
                    available(&home.join("bin"), name)
                        || available(&home.join("Scripts"), name)
                        || available(home, name)
                })
        };
        let has_runner = matches!(first, "uv" | "poetry") && runner_in_env(first);
        if !has_venv
            && !has_tc
            && !has_runner
            && !available(dir, "python")
            && !available(dir, "python3")
        {
            issues.push(
                tr(
                    "未找到 Python 解释器或项目 .venv，请检查工具链",
                    "Python interpreter or project .venv not found; check Toolchains",
                )
                .into(),
            );
        }
        if matches!(first, "uv" | "poetry") && !runner_in_env(first) {
            issues.push(tf!(
                "未找到 Python 包管理器 {first}",
                "Python package manager {first} not found"
            ));
        }
    } else if !available(dir, cmd)
        && !selected.as_ref().is_some_and(|t| {
            let home = Path::new(&t.home_path);
            available(&home.join("bin"), cmd) || (kind == "node" && available(home, cmd))
        })
    {
        issues.push(tf!(
            "未找到 {cmd}，请检查工具链",
            "{cmd} not found; check Toolchains"
        ));
    }
    if matches!(first, "npm" | "pnpm" | "bun" | "yarn")
        && !available(dir, first)
        && !selected.is_some_and(|t| {
            let home = Path::new(&t.home_path);
            available(&home.join("bin"), first) || available(home, first)
        })
    {
        issues.push(tf!(
            "未找到包管理器 {first}",
            "Package manager {first} not found"
        ));
    }
}

// Share the OS snapshots and cache only the presence of a secret within a check.
struct Diagnostics<'a> {
    state: &'a AppState,
    project: &'a Project,
    flow: &'a Workflow,
    tools: Vec<Toolchain>,
    ports: Option<HashMap<u16, Vec<u32>>>,
    managed: HashMap<u32, String>,
    secrets: HashMap<String, bool>,
}

impl<'a> Diagnostics<'a> {
    fn new(state: &'a AppState, project: &'a Project, flow: &'a Workflow) -> AppResult<Self> {
        Ok(Self {
            state,
            project,
            flow,
            tools: state.db.list_toolchains(None)?,
            ports: None,
            managed: HashMap::new(),
            secrets: HashMap::new(),
        })
    }

    fn inspect(&mut self, mut svc: Service) -> AppResult<Vec<String>> {
        self.flow.apply(&mut svc)?;
        let id = &svc.id;
        let mut issues = vec![];
        if !Path::new(&svc.working_dir).is_dir() {
            issues.push(tr("工作目录不存在", "Working directory does not exist").into());
        }
        check_tools(&svc, self.project, &self.tools, &mut issues);
        static REFS: std::sync::LazyLock<regex::Regex> = std::sync::LazyLock::new(|| {
            regex::Regex::new(r"\{\{secret:([A-Za-z0-9_.:-]+)\}\}").unwrap()
        });
        let mut seen = HashSet::new();
        for hit in REFS.captures_iter(&svc.env_json) {
            let key = hit.get(1).unwrap().as_str();
            if seen.insert(key)
                && !*self
                    .secrets
                    .entry(key.to_owned())
                    .or_insert_with(|| self.state.secrets.get(key).is_some())
            {
                issues.push(tf!("缺少凭据 {}", "Missing secret {}", &hit[1]));
            }
        }
        if let Some(port) = svc.expected_port {
            if self.ports.is_none() {
                self.ports = Some(crate::ports::listener_pids_by_port()?);
                self.managed = self.state.processes.all_managed_pids();
            }
            if let Some(pids) = self.ports.as_ref().and_then(|ports| ports.get(&port)) {
                let allowed = self.flow.external.contains(id);
                if pids
                    .iter()
                    .any(|pid| self.managed.get(pid).map_or(!allowed, |s| s != id))
                {
                    issues.push(tf!(
                        "端口 {port} 被占用，PID {pids:?}",
                        "Port {port} is in use (PID {pids:?})"
                    ));
                }
            }
        }
        if let Some(probe) = self.flow.probes.get(id) {
            if let Err(err) = probe.validate() {
                issues.push(err.to_string());
            } else if !probe.http_path.trim().is_empty() && svc.expected_port.is_none() {
                issues.push(
                tr(
                    "已配置 HTTP 就绪路径但未填写预期端口，建议填写预期端口以稳定探测",
                    "HTTP readiness path is set without an expected port; set expected port for reliable probing",
                )
                .into(),
            );
            }
        }
        Ok(issues)
    }
}

fn load_project(state: &AppState, id: &str) -> AppResult<Project> {
    state
        .db
        .get_project(id)?
        .ok_or_else(|| AppError::NotFound(tr("项目已删除", "Project was deleted").into()))
}

fn diagnose(state: &AppState, id: &str) -> AppResult<Vec<String>> {
    let svc = state
        .db
        .get_service(id)?
        .ok_or_else(|| AppError::NotFound(tr("服务不存在", "Service not found").into()))?;
    let project = load_project(state, &svc.project_id)?;
    let flow = Workflow::load(&state.db, &svc.project_id)?;
    Diagnostics::new(state, &project, &flow)?.inspect(svc)
}

#[tauri::command]
pub async fn diagnose_service(
    state: State<'_, Arc<AppState>>,
    id: String,
) -> AppResult<Vec<String>> {
    let shared = state.inner().clone();
    tokio::task::spawn_blocking(move || diagnose(&shared, &id))
        .await
        .map_err(|e| AppError::Internal(e.to_string()))?
}

#[derive(serde::Serialize)]
pub struct LaunchPlan {
    ordered: bool,
    tiers: Vec<Vec<PlanEntry>>,
}

#[derive(serde::Serialize)]
struct PlanEntry {
    id: String,
    dependency: bool,
    issues: Vec<String>,
}

fn launch_plan(
    state: &AppState,
    project: &str,
    name: Option<&str>,
    check: bool,
) -> AppResult<LaunchPlan> {
    let project = load_project(state, project)?;
    let flow = Workflow::load(&state.db, &project.id)?;
    let requested = name
        .map(|key| {
            flow.sets.get(key).map(Vec::as_slice).ok_or_else(|| {
                AppError::NotFound(
                    tr("此启动集合已删除", "This launch set no longer exists").into(),
                )
            })
        })
        .transpose()?;
    let tiers = flow.tiers(state.db.list_services(Some(&project.id))?, requested)?;
    let mut diagnostics = check
        .then(|| Diagnostics::new(state, &project, &flow))
        .transpose()?;
    let mut claims: HashMap<u16, Vec<&str>> = HashMap::new();
    for svc in tiers.iter().flatten() {
        if let Some(port) = svc.expected_port {
            claims.entry(port).or_default().push(&svc.name);
        }
    }
    let mut rows = Vec::new();
    for tier in &tiers {
        let mut stage = Vec::new();
        for service in tier {
            let mut issues = vec![];
            if let Some(context) = &mut diagnostics {
                match context.inspect(service.clone()) {
                    Ok(found) => issues = found,
                    Err(err) => issues.push(err.to_string()),
                }
                if let Some(port) = service.expected_port {
                    let names = &claims[&port];
                    if names.len() > 1 {
                        issues.push(tf!(
                            "多个服务配置了同一端口 {port}（{}）",
                            "Several services specify port {port} ({})",
                            names.join(", ")
                        ));
                    }
                }
            }
            stage.push(PlanEntry {
                id: service.id.clone(),
                dependency: requested.is_some_and(|ids| !ids.contains(&service.id)),
                issues,
            });
        }
        rows.push(stage);
    }
    Ok(LaunchPlan {
        ordered: flow.wait_between_tiers(project.wait_for_port_ready),
        tiers: rows,
    })
}

#[tauri::command]
pub async fn get_launch_plan(
    state: State<'_, Arc<AppState>>,
    project: String,
    name: Option<String>,
    check: bool,
) -> AppResult<LaunchPlan> {
    let shared = state.inner().clone();
    tokio::task::spawn_blocking(move || launch_plan(&shared, &project, name.as_deref(), check))
        .await
        .map_err(|e| AppError::Internal(e.to_string()))?
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::{db::Database, secrets::InMemorySecretStore};
    use serde_json::{from_value, json};

    #[test]
    fn plan_expands_only_selected_dependencies_and_checks_saved_configuration() {
        let temp = tempfile::tempdir().unwrap();
        let db = Arc::new(Database::open_in_memory().unwrap());
        let state = AppState::with_parts(
            db.clone(),
            Arc::new(InMemorySecretStore::new()),
            temp.path().into(),
        );
        let p = db
            .create_project(from_value(json!({"name":"demo"})).unwrap())
            .unwrap();
        let listener = std::net::TcpListener::bind("127.0.0.1:0").unwrap();
        let port = listener.local_addr().unwrap().port();
        let create = |name: &str, dir: &Path| {
            db.create_service(from_value(json!({
            "name":name, "root_dir":temp.path(), "working_dir":dir, "project_id":p.id,
            "kind":"custom","command":"echo private-command", "expected_port":port,
            "env_json":json!({"TOKEN":"{{secret:MISSING_KEY}}", "OTHER":"{{secret:READY_KEY}}"}).to_string()
        })).unwrap()).unwrap()
        };
        let api = create("api", temp.path());
        let web = create("web", &temp.path().join("missing"));
        create("excluded", temp.path());
        let mut flow = Workflow::default();
        flow.sets.insert("dev".into(), vec![web.id.clone()]);
        flow.requires.insert(web.id.clone(), vec![api.id.clone()]);
        flow.save(&db, &p.id).unwrap();
        state.secrets.set("READY_KEY", "private-value").unwrap();

        let plan = launch_plan(&state, &p.id, Some("dev"), false).unwrap();
        assert!(plan.ordered);
        assert_eq!(plan.tiers.len(), 2);
        assert_eq!(plan.tiers[0][0].id, api.id);
        assert!(plan.tiers[0][0].dependency);
        assert_eq!(plan.tiers[1][0].id, web.id);
        assert!(!plan.tiers[1][0].dependency);
        assert!(plan.tiers.iter().flatten().all(|row| row.issues.is_empty()));
        let report = launch_plan(&state, &p.id, Some("dev"), true).unwrap();
        let output = serde_json::to_string(&report).unwrap();
        for value in ["private-value", "private-command", "READY_KEY", "excluded"] {
            assert!(!output.contains(value));
        }
        for value in ["MISSING_KEY", "api, web", &port.to_string()] {
            assert!(output.contains(value));
        }
        assert_eq!(
            report.tiers[1][0].issues.len(),
            report.tiers[0][0].issues.len() + 1
        );
        assert_eq!(
            diagnose(&state, &api.id).unwrap().len() + 1,
            report.tiers[0][0].issues.len()
        );
        assert_eq!(
            launch_plan(&state, &p.id, None, false)
                .unwrap()
                .tiers
                .iter()
                .flatten()
                .count(),
            3
        );
        assert!(launch_plan(&state, &p.id, Some("gone"), true).is_err());
        assert!(state.processes.get_snapshots().is_empty());
    }

    #[test]
    fn check_tools_handles_quoted_wrapper_paths_with_spaces() {
        let tmp = tempfile::tempdir().unwrap();
        let proj_dir = tmp.path().join("my java app");
        std::fs::create_dir_all(&proj_dir).unwrap();
        let wrapper = proj_dir.join("gradlew");
        std::fs::write(&wrapper, "#!/bin/sh\n").unwrap();

        let project = Project {
            id: "p1".into(),
            name: "demo".into(),
            root_dir: proj_dir.to_string_lossy().into_owned(),
            default_jdk_id: None,
            default_maven_id: None,
            default_gradle_id: None,
            wait_for_port_ready: false,
            notes: String::new(),
            sort_order: 0,
            created_at: String::new(),
            updated_at: String::new(),
        };
        let mut svc = Service {
            id: "s1".into(),
            project_id: "p1".into(),
            name: "api".into(),
            kind: "java_gradle".into(),
            root_dir: proj_dir.to_string_lossy().into_owned(),
            working_dir: proj_dir.to_string_lossy().into_owned(),
            module_name: String::new(),
            command: format!("\"{}\" bootRun", wrapper.display()),
            pre_command: String::new(),
            jdk_id: None,
            jvm_args: String::new(),
            spring_profile: String::new(),
            env_json: "{}".into(),
            expected_port: None,
            auto_start_order: 0,
            auto_build_before_start: false,
            sort_order: 0,
            created_at: String::new(),
            updated_at: String::new(),
        };

        let mut issues = Vec::new();
        check_tools(&svc, &project, &[], &mut issues);
        assert!(
            !issues.iter().any(|m| m.contains("gradlew")),
            "existing quoted wrapper with spaces must not be reported missing: {issues:?}"
        );

        svc.command = format!("\"{}\" bootRun", proj_dir.join("missing/gradlew").display());
        issues.clear();
        check_tools(&svc, &project, &[], &mut issues);
        assert!(
            issues.iter().any(|m| m.contains("gradlew")),
            "missing quoted wrapper with spaces should be reported: {issues:?}"
        );
    }
}

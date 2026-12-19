use crate::{
    error::{AppError, AppResult},
    i18n::tr,
    process::Batch,
    state::AppState,
    tf,
    workflow::Workflow,
};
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

fn check_tools(
    svc: &crate::models::Service,
    state: &AppState,
    issues: &mut Vec<String>,
) -> AppResult<()> {
    let tools = state.db.list_toolchains(None)?;
    let project = state.db.get_project(&svc.project_id)?;
    let dir = Path::new(&svc.working_dir);
    if svc.kind.starts_with("java_") {
        let jdk = crate::toolchain::resolve_effective_jdk(svc, project.as_ref(), &tools).toolchain;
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
        _ => return Ok(()),
    };
    let selected =
        crate::toolchain::resolve_build_toolchain(kind, project.as_ref(), &tools).toolchain;
    let first = svc
        .command
        .split_whitespace()
        .next()
        .unwrap_or("")
        .trim_matches('"');
    if first.contains("mvnw") || first.contains("gradlew") {
        if !dir.join(first).is_file() {
            issues.push(tf!("项目缺少 {first}", "Missing wrapper script {first}"));
        }
    } else if kind == "python" {
        let has_venv =
            crate::toolchain::find_local_python_venv(dir, Path::new(&svc.root_dir)).is_some();
        let has_tc = selected.as_ref().is_some_and(|t| {
            crate::toolchain::python_executable_in_dir(Path::new(&t.home_path)).is_some()
        });
        let has_runner = matches!(first, "uv" | "poetry") && available(dir, first);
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
        if matches!(first, "uv" | "poetry") && !available(dir, first) {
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
    Ok(())
}

fn diagnose(state: &AppState, id: &str) -> AppResult<Vec<String>> {
    let mut svc = state
        .db
        .get_service(id)?
        .ok_or_else(|| AppError::NotFound(tr("服务不存在", "Service not found").into()))?;
    let flow = Workflow::load(&state.db, &svc.project_id)?;
    flow.apply(&mut svc)?;
    let mut issues = vec![];
    if !Path::new(&svc.working_dir).is_dir() {
        issues.push(tr("工作目录不存在", "Working directory does not exist").into());
    }
    check_tools(&svc, state, &mut issues)?;
    let refs = regex::Regex::new(r"\{\{secret:([A-Za-z0-9_.:-]+)\}\}").unwrap();
    for hit in refs.captures_iter(&svc.env_json) {
        if state.secrets.get(&hit[1]).is_none() {
            issues.push(tf!("缺少凭据 {}", "Missing secret {}", &hit[1]));
        }
    }
    if let Some(port) = svc.expected_port {
        let managed = state.processes.all_managed_pids();
        let listeners = crate::ports::listener_pids_by_port()?;
        if let Some(pids) = listeners.get(&port) {
            let allowed = flow.external.iter().any(|s| s == id);
            if pids
                .iter()
                .any(|pid| managed.get(pid).map_or(!allowed, |s| s != id))
            {
                issues.push(tf!(
                    "端口 {port} 被占用，PID {pids:?}",
                    "Port {port} is in use (PID {pids:?})"
                ));
            }
        }
    }
    if let Some(probe) = flow.probes.get(id) {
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

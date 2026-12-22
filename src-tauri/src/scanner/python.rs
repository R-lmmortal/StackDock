//! Python Service Scanner (FastAPI / Uvicorn / Django / Flask / Streamlit / Script)

use super::*;

pub(super) fn has_python_project_markers(dir: &Path) -> bool {
    [
        "pyproject.toml",
        "requirements.txt",
        "manage.py",
        "Pipfile",
        "setup.py",
        "environment.yml",
        "environment.yaml",
    ]
    .iter()
    .any(|f| dir.join(f).is_file())
}

pub(crate) fn parse_pyproject_name(content: &str) -> Option<String> {
    let mut section = "";
    for raw_line in content.lines() {
        let line = raw_line.trim();
        if line.is_empty() || line.starts_with('#') {
            continue;
        }
        if line.starts_with('[') && line.ends_with(']') {
            section = line.trim_matches(['[', ']']).trim();
            continue;
        }
        if matches!(section, "project" | "tool.poetry") {
            if let Some(rest) = line.strip_prefix("name") {
                let rest = rest.trim_start();
                if let Some(val) = rest.strip_prefix('=') {
                    let clean = val
                        .split('#')
                        .next()
                        .unwrap_or("")
                        .trim()
                        .trim_matches(['"', '\''])
                        .trim();
                    if !clean.is_empty() {
                        return Some(clean.to_string());
                    }
                }
            }
        }
    }
    None
}

pub(super) fn extract_dotenv_port(dir: &Path) -> Option<u16> {
    for fname in [".env", ".env.local", ".env.development"] {
        let Ok(content) = fs::read_to_string(dir.join(fname)) else {
            continue;
        };
        for raw in content.lines() {
            let line = raw.trim();
            if line.is_empty() || line.starts_with('#') {
                continue;
            }
            if let Some((k, v)) = line.split_once('=') {
                let key = k.trim().to_ascii_uppercase();
                if matches!(
                    key.as_str(),
                    "PORT" | "APP_PORT" | "SERVER_PORT" | "API_PORT"
                ) {
                    if let Ok(port) = v.trim().trim_matches(['"', '\'']).parse::<u16>() {
                        if port > 0 {
                            return Some(port);
                        }
                    }
                }
            }
        }
    }
    None
}

fn find_fastapi_target(py_dir: &Path) -> Option<String> {
    let candidates = [
        ("app/main.py", "app.main"),
        ("main.py", "main"),
        ("src/main.py", "src.main"),
        ("api/main.py", "api.main"),
        ("app/app.py", "app.app"),
        ("app.py", "app"),
        ("server.py", "server"),
        ("src/app.py", "src.app"),
    ];
    let mut fallback: Option<String> = None;
    for (rel, module_path) in candidates {
        let p = py_dir.join(rel);
        let Ok(content) = fs::read_to_string(&p) else {
            continue;
        };
        if content.contains("FastAPI(") || content.contains("Starlette(") {
            return Some(format!("{module_path}:app"));
        }
        if fallback.is_none() {
            fallback = Some(format!("{module_path}:app"));
        }
    }
    fallback
}

fn find_first_existing_py<'a>(py_dir: &Path, names: &'a [&'a str]) -> Option<&'a str> {
    names.iter().copied().find(|rel| py_dir.join(rel).is_file())
}

pub(super) fn scan_python_project(
    py_dir: &Path,
    project_root: &Path,
    candidates: &mut Vec<ScannedServiceCandidate>,
    visited: &mut HashSet<String>,
) {
    let key = normalize_path_key(py_dir);
    if !visited.insert(key) {
        return;
    }

    let pyproject = fs::read_to_string(py_dir.join("pyproject.toml")).unwrap_or_default();
    let requirements = fs::read_to_string(py_dir.join("requirements.txt")).unwrap_or_default();
    let conda_file = ["environment.yml", "environment.yaml"]
        .iter()
        .find_map(|name| fs::read_to_string(py_dir.join(name)).ok());
    let deps_low = format!(
        "{}\n{}\n{}",
        pyproject.to_ascii_lowercase(),
        requirements.to_ascii_lowercase(),
        conda_file
            .as_deref()
            .unwrap_or_default()
            .to_ascii_lowercase()
    );

    let has_uv = py_dir.join("uv.lock").is_file()
        || project_root.join("uv.lock").is_file()
        || deps_low.contains("[tool.uv]");
    let has_poetry = py_dir.join("poetry.lock").is_file()
        || project_root.join("poetry.lock").is_file()
        || deps_low.contains("[tool.poetry]");
    let has_venv = crate::toolchain::find_local_python_venv(py_dir, project_root).is_some();

    let runner_label = if has_uv {
        "uv"
    } else if has_poetry {
        "Poetry"
    } else if has_venv {
        ".venv"
    } else if conda_file.is_some() {
        "Conda"
    } else {
        "Python"
    };
    let py_bin = if cfg!(windows) { "python" } else { "python3" };
    let pip_cmd = if cfg!(windows) {
        "pip"
    } else {
        "python3 -m pip"
    };
    let pre_command = if has_uv {
        "uv sync".to_string()
    } else if has_poetry {
        "poetry install".to_string()
    } else if py_dir.join("requirements.txt").is_file() {
        format!("{pip_cmd} install -r requirements.txt")
    } else if py_dir.join("pyproject.toml").is_file() {
        format!("{pip_cmd} install -e .")
    } else {
        String::new()
    };

    let run_mod = |module: &str, args: &str| -> String {
        if has_uv {
            format!("uv run {module} {args}")
        } else if has_poetry {
            format!("poetry run {module} {args}")
        } else {
            format!("{py_bin} -m {module} {args}")
        }
    };
    let run_py = |script_and_args: &str| -> String {
        if has_uv {
            format!("uv run python {script_and_args}")
        } else if has_poetry {
            format!("poetry run python {script_and_args}")
        } else {
            format!("{py_bin} {script_and_args}")
        }
    };

    let env_port = extract_dotenv_port(py_dir);
    let has_manage_py = py_dir.join("manage.py").is_file();
    let fastapi_target = find_fastapi_target(py_dir);
    let is_fastapi = deps_low.contains("fastapi")
        || deps_low.contains("uvicorn")
        || fastapi_target.as_ref().is_some_and(|_| {
            [
                "app/main.py",
                "main.py",
                "src/main.py",
                "api/main.py",
                "app.py",
            ]
            .iter()
            .filter_map(|rel| fs::read_to_string(py_dir.join(rel)).ok())
            .any(|c| c.contains("FastAPI("))
        });

    let (command, expected_port, framework_desc) = if has_manage_py {
        let port = env_port.unwrap_or(8000);
        (
            run_py(&format!("manage.py runserver 0.0.0.0:{port}")),
            Some(port),
            format!("Python · Django ({runner_label})"),
        )
    } else if is_fastapi {
        let target = fastapi_target.unwrap_or_else(|| "main:app".into());
        let port = env_port.unwrap_or(8000);
        (
            run_mod(
                "uvicorn",
                &format!("{target} --reload --host 0.0.0.0 --port {port}"),
            ),
            Some(port),
            format!("Python · FastAPI / Uvicorn ({runner_label})"),
        )
    } else if deps_low.contains("streamlit") {
        let entry = find_first_existing_py(
            py_dir,
            &[
                "app.py",
                "main.py",
                "streamlit_app.py",
                "Home.py",
                "src/app.py",
            ],
        )
        .unwrap_or("app.py");
        let port = env_port.unwrap_or(8501);
        (
            run_mod("streamlit", &format!("run {entry} --server.port {port}")),
            Some(port),
            format!("Python · Streamlit ({runner_label})"),
        )
    } else if deps_low.contains("flask") {
        let entry = find_first_existing_py(py_dir, &["app.py", "wsgi.py", "main.py", "server.py"])
            .unwrap_or("app.py");
        let app_mod = entry.trim_end_matches(".py").replace('/', ".");
        let port = env_port.unwrap_or(5000);
        (
            run_mod(
                "flask",
                &format!("--app {app_mod} run --debug --host 0.0.0.0 --port {port}"),
            ),
            Some(port),
            format!("Python · Flask ({runner_label})"),
        )
    } else if let Some(entry) = find_first_existing_py(
        py_dir,
        &[
            "main.py",
            "app.py",
            "server.py",
            "run.py",
            "app/main.py",
            "src/main.py",
        ],
    ) {
        (
            run_py(entry),
            env_port,
            crate::tf!(
                "Python 应用 ({runner_label} · {entry})",
                "Python App ({runner_label} · {entry})"
            ),
        )
    } else {
        // Pure Python library without a runnable server/entry script — avoid noisy candidates.
        return;
    };

    let name = parse_pyproject_name(&pyproject).unwrap_or_else(|| {
        py_dir
            .file_name()
            .and_then(|n| n.to_str())
            .unwrap_or("python-service")
            .to_string()
    });
    let rel_mod = py_dir
        .strip_prefix(project_root)
        .ok()
        .map(|p| p.to_string_lossy().replace('\\', "/"))
        .unwrap_or_default();

    candidates.push(ScannedServiceCandidate {
        name,
        kind: "python".into(),
        root_dir: display_path(project_root),
        working_dir: display_path(py_dir),
        module_name: rel_mod,
        command,
        pre_command,
        expected_port,
        description: framework_desc,
        recommended: true,
        runtime_id: None,
    });
}

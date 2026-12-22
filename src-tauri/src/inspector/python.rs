//! Module collection for Python services.

use super::*;

/// Collects the single module of a Python service. Returns the build tool label.
pub(super) fn collect_python(ctx: &InspectCtx<'_>, out: &mut Collected) -> String {
    let service = ctx.service;
    let svc_root = &ctx.svc_root;
    let svc_wd = &ctx.svc_wd;
    let tree_root = &ctx.tree_root;
    let started_at = ctx.started_at;
    let Collected {
        modules,
        build_texts,
        detected_app_name,
        name_source,
        config_files,
        current_module_dir,
        ..
    } = out;

    *current_module_dir = svc_wd.clone();
    let has_uv = svc_wd.join("uv.lock").is_file() || svc_root.join("uv.lock").is_file();
    let has_poetry = svc_wd.join("poetry.lock").is_file() || svc_root.join("poetry.lock").is_file();
    let explicit = crate::toolchain::explicit_python_home(&service.command);
    let has_venv =
        explicit.is_some() || crate::toolchain::find_local_python_venv(svc_wd, svc_root).is_some();
    let build_tool_label: String = if let Some(python) = explicit {
        python.label
    } else if has_uv {
        "Python (uv)".into()
    } else if has_poetry {
        "Python (Poetry)".into()
    } else if has_venv {
        "Python (.venv)".into()
    } else {
        "Python".into()
    };

    if let Ok(raw) = fs::read_to_string(svc_wd.join("pyproject.toml")) {
        config_files.push("pyproject.toml".into());
        if let Some(n) = crate::scanner::parse_pyproject_name(&raw) {
            *detected_app_name = Some(n);
            *name_source = Some("pyproject.toml".into());
        }
        build_texts.push(("pyproject.toml".into(), raw));
    }
    if let Ok(raw) = fs::read_to_string(svc_wd.join("requirements.txt")) {
        config_files.push("requirements.txt".into());
        build_texts.push(("requirements.txt".into(), raw));
    }
    for env_f in [".env", ".env.local", "manage.py"] {
        if svc_wd.join(env_f).is_file() {
            config_files.push(env_f.into());
        }
    }
    let (source_files, modified_after_start, latest_mtime) =
        scan_module_source_stats(svc_wd, started_at);
    modules.push(ModuleNode {
        id: service.name.clone(),
        name: service.name.clone(),
        rel_path: rel_display(svc_wd, tree_root),
        abs_path: display_path(svc_wd),
        role: "entry".into(),
        role_label: crate::i18n::tr("Python 服务", "Python Service").into(),
        is_current: true,
        is_runnable: true,
        main_class: Some(service.command.clone()),
        source_files,
        has_build_output: has_venv,
        modified_after_start,
        last_modified_at: latest_mtime.map(system_time_to_iso),
        depends_on: Vec::new(),
    });
    build_tool_label
}

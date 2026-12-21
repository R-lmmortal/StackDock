//! Module collection for Node.js services.

use super::*;

/// Collects the single module of a Node.js package service. Returns the build tool label.
pub(super) fn collect_node(ctx: &InspectCtx<'_>, out: &mut Collected) -> String {
    let service = ctx.service;
    let svc_root = &ctx.svc_root;
    let svc_wd = &ctx.svc_wd;
    let tree_root = &ctx.tree_root;
    let started_at = ctx.started_at;
    let Collected {
        modules,
        detected_app_name,
        name_source,
        config_files,
        current_module_dir,
        ..
    } = out;

    *current_module_dir = svc_wd.clone();
    let pm = if svc_wd.join("pnpm-lock.yaml").is_file() || svc_root.join("pnpm-lock.yaml").is_file()
    {
        "pnpm"
    } else if svc_wd.join("yarn.lock").is_file() || svc_root.join("yarn.lock").is_file() {
        "yarn"
    } else if svc_wd.join("bun.lockb").is_file() || svc_wd.join("bun.lock").is_file() {
        "bun"
    } else {
        "npm"
    };
    let build_tool_label = format!("Node.js ({pm})");
    if let Ok(raw) = fs::read_to_string(svc_wd.join("package.json")) {
        config_files.push("package.json".into());
        if let Ok(pkg) = serde_json::from_str::<Value>(&raw) {
            if let Some(n) = pkg
                .get("name")
                .and_then(|v| v.as_str())
                .map(str::trim)
                .filter(|s| !s.is_empty())
            {
                *detected_app_name = Some(n.to_string());
                *name_source = Some("package.json".into());
            }
        }
    }
    for cfg in [
        "vite.config.ts",
        "vite.config.js",
        "vue.config.js",
        "next.config.mjs",
        "next.config.ts",
    ] {
        if svc_wd.join(cfg).is_file() {
            config_files.push(cfg.into());
        }
    }
    let (source_files, modified_after_start, latest_mtime) =
        scan_module_source_stats(svc_wd, started_at);
    modules.push(ModuleNode {
        id: service.name.clone(),
        name: service.name.clone(),
        rel_path: rel_display(svc_wd, tree_root),
        abs_path: display_path(svc_wd),
        role: "frontend".into(),
        role_label: crate::i18n::tr("前端工程", "Frontend").into(),
        is_current: true,
        is_runnable: true,
        main_class: Some(service.command.clone()),
        source_files,
        has_build_output: has_module_build_output(svc_wd),
        modified_after_start,
        last_modified_at: latest_mtime.map(system_time_to_iso),
        depends_on: Vec::new(),
    });
    build_tool_label
}

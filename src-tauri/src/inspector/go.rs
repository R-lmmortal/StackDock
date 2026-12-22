//! Module collection for Go services.

use super::*;
use crate::process::{go_package_dir, parse_go_run};
use crate::scanner::{
    find_go_module_dir, go_config_files, go_direct_requires, go_service_name, parse_go_module_path,
};

/// Collects the single module of a Go service. Returns the build tool label.
pub(super) fn collect_go(ctx: &InspectCtx<'_>, out: &mut Collected) -> String {
    let service = ctx.service;
    let svc_wd = &ctx.svc_wd;
    let module_dir =
        find_go_module_dir(svc_wd, &ctx.svc_root).unwrap_or_else(|| svc_wd.to_path_buf());
    let package_dir = go_package_dir(service);
    out.current_module_dir = module_dir.clone();

    if let Ok(raw) = fs::read_to_string(module_dir.join("go.mod")) {
        out.config_files.push("go.mod".into());
        if let Some(path) = parse_go_module_path(&raw) {
            // Without a `go run` target the main package is unknown, so there is no name to suggest.
            if parse_go_run(&service.command).is_some() {
                let pkg_rel = package_dir
                    .strip_prefix(&module_dir)
                    .map(|p| p.to_string_lossy().replace('\\', "/"))
                    .unwrap_or_default();
                out.detected_app_name = Some(go_service_name(&path, &pkg_rel));
                out.name_source = Some("go.mod".into());
            }
        }
        out.build_texts
            .push(("go.mod".into(), go_direct_requires(&raw)));
    }
    for file in [".env", ".env.local", ".air.toml"] {
        if module_dir.join(file).is_file() {
            out.config_files.push(file.into());
        }
    }
    out.config_files.extend(go_config_files(&module_dir));

    let (source_files, modified_after_start, latest_mtime) =
        scan_module_source_stats(&module_dir, ctx.started_at);
    out.modules.push(ModuleNode {
        id: service.name.clone(),
        name: service.name.clone(),
        rel_path: rel_display(&package_dir, &ctx.tree_root),
        abs_path: display_path(&package_dir),
        role: "entry".into(),
        role_label: crate::i18n::tr("Go 服务", "Go Service").into(),
        is_current: true,
        is_runnable: true,
        main_class: Some(service.command.clone()),
        source_files,
        has_build_output: has_go_binary_in_dir(&svc_wd.join("bin"))
            || (svc_wd != &module_dir && has_go_binary_in_dir(&module_dir.join("bin"))),
        modified_after_start,
        last_modified_at: latest_mtime.map(system_time_to_iso),
        depends_on: Vec::new(),
    });

    if ctx.svc_root.join("go.work").is_file() {
        "Go Workspace".into()
    } else {
        "Go Modules".into()
    }
}

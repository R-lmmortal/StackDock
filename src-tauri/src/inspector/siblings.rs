//! Cross-service frontend <-> backend proxy relationship detection.

use super::*;

/// Links sibling services that proxy to (or are proxied by) this service, adding them as
/// modules and proxy edges. Returns human-readable link descriptions.
pub(super) fn link_sibling_services(
    ctx: &InspectCtx<'_>,
    sibling_services: &[Service],
    out: &mut Collected,
) -> Vec<String> {
    let service = ctx.service;
    let tree_root = &ctx.tree_root;
    let started_at = ctx.started_at;
    let Collected {
        modules,
        edges,
        current_module_dir,
        ..
    } = out;

    let mut sibling_service_links: Vec<String> = Vec::new();
    let current_id = modules
        .iter()
        .find(|m| m.is_current)
        .map(|m| m.id.clone())
        .unwrap_or_else(|| service.name.clone());

    if service.kind == "node" {
        let proxies = detect_node_proxy_targets(current_module_dir);
        for (_, target_url, src_file) in proxies {
            if let Some(target_port) = extract_port_from_url(&target_url) {
                for sib in sibling_services {
                    if sib.id != service.id && sib.expected_port == Some(target_port) {
                        sibling_service_links.push(crate::tf!(
                            "代理转发至后端服务 {} (:{target_port} · {src_file})",
                            "Proxies to backend {} (:{target_port} · {src_file})",
                            sib.name
                        ));
                        let sib_id = format!("svc:{}", sib.name);
                        if !modules.iter().any(|m| m.id == sib_id) {
                            modules.push(ModuleNode {
                                id: sib_id.clone(),
                                name: sib.name.clone(),
                                rel_path: rel_display(Path::new(&sib.working_dir), tree_root),
                                abs_path: sib.working_dir.clone(),
                                role: "entry".into(),
                                role_label: crate::i18n::tr("后端服务", "Backend Service").into(),
                                is_current: false,
                                is_runnable: true,
                                main_class: None,
                                source_files: 0,
                                has_build_output: false,
                                modified_after_start: false,
                                last_modified_at: None,
                                depends_on: Vec::new(),
                            });
                            edges.push(ModuleEdge {
                                from: current_id.clone(),
                                to: sib_id,
                                scope: "proxy".into(),
                            });
                        }
                    }
                }
            }
        }
    } else if let Some(my_port) = service.expected_port {
        // Check if any sibling Node service proxies to this backend port!
        for sib in sibling_services {
            if sib.id == service.id || sib.kind != "node" {
                continue;
            }
            let sib_dir = PathBuf::from(&sib.working_dir);
            let proxies = detect_node_proxy_targets(&sib_dir);
            let hits_me = proxies
                .iter()
                .any(|(_, url, _)| extract_port_from_url(url) == Some(my_port));
            if hits_me || sib_dir.starts_with(tree_root) {
                if hits_me {
                    sibling_service_links.push(crate::tf!(
                        "前端 {} 代理调用本服务 (:{my_port})",
                        "Frontend {} proxies to this service (:{my_port})",
                        sib.name
                    ));
                } else {
                    sibling_service_links.push(crate::tf!(
                        "同项目前端服务 {} ({})",
                        "Sibling frontend {} ({})",
                        sib.name,
                        sib.expected_port
                            .map(|p| format!(":{p}"))
                            .unwrap_or_else(|| "Node".into())
                    ));
                }
                let sib_id = format!("fe:{}", sib.name);
                if !modules.iter().any(|m| m.id == sib_id) {
                    let (sf, mod_after, mtime) = scan_module_source_stats(&sib_dir, started_at);
                    modules.push(ModuleNode {
                        id: sib_id.clone(),
                        name: sib.name.clone(),
                        rel_path: rel_display(&sib_dir, tree_root),
                        abs_path: display_path(&sib_dir),
                        role: "frontend".into(),
                        role_label: crate::i18n::tr("前端工程", "Frontend").into(),
                        is_current: false,
                        is_runnable: true,
                        main_class: Some(sib.command.clone()),
                        source_files: sf,
                        has_build_output: has_module_build_output(&sib_dir),
                        modified_after_start: mod_after,
                        last_modified_at: mtime.map(system_time_to_iso),
                        depends_on: if hits_me {
                            vec![current_id.clone()]
                        } else {
                            Vec::new()
                        },
                    });
                    if hits_me {
                        edges.push(ModuleEdge {
                            from: sib_id,
                            to: current_id.clone(),
                            scope: "proxy".into(),
                        });
                    }
                }
            }
        }
    }
    sibling_service_links
}

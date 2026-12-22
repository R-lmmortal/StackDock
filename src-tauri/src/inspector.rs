use std::collections::{HashMap, HashSet};
use std::fs;
use std::path::{Path, PathBuf};
use std::sync::OnceLock;
use std::time::{Duration, SystemTime};

use chrono::{DateTime, Utc};
use regex::Regex;
use serde_json::Value;

use crate::error::AppResult;
use crate::models::{
    ArtifactInfo, DirectoryNode, ExternalComponent, ModuleEdge, ModuleNode, Project, Service,
    ServiceArchitecture,
};
use crate::scanner::{
    display_path, extract_yaml_value, find_java_main_entry, gradle_boot_jar_disabled,
    gradle_has_application_plugin, gradle_has_boot_plugin, inspect_spring_config, is_ignored_dir,
    normalize_path_key, parse_gradle_archive_base_name, parse_gradle_includes,
    parse_gradle_project_dirs, parse_gradle_root_project_name, parse_pom_xml,
    read_gradle_build_file, resolve_real_java_service_name, strip_gradle_comments, ParsedPom,
};

fn system_time_to_iso(t: SystemTime) -> String {
    let dt: DateTime<Utc> = t.into();
    dt.to_rfc3339()
}

fn rel_display(path: &Path, base: &Path) -> String {
    path.strip_prefix(base)
        .ok()
        .map(|p| p.to_string_lossy().replace('\\', "/"))
        .unwrap_or_else(|| {
            path.file_name()
                .and_then(|n| n.to_str())
                .unwrap_or("")
                .to_string()
        })
}

mod externals;
mod go;
mod gradle;
mod maven;
mod modules;
mod node;
mod pattern;
mod python;
mod siblings;
#[cfg(test)]
mod tests;
mod tree;

pub(crate) use gradle::parse_gradle_project_deps;

use externals::{detect_external_components, detect_node_proxy_targets, extract_port_from_url};
use go::collect_go;
use gradle::collect_gradle;
use maven::collect_maven;
use modules::{
    classify_module_role, find_latest_artifact, has_go_binary_in_dir, has_module_build_output,
    scan_module_source_stats,
};
use node::collect_node;
use pattern::infer_architecture_pattern;
use python::collect_python;
use siblings::link_sibling_services;
use tree::build_directory_tree;

/// Read-only inputs shared by the per-kind module collectors.
struct InspectCtx<'a> {
    service: &'a Service,
    svc_root: PathBuf,
    svc_wd: PathBuf,
    tree_root: PathBuf,
    started_at: Option<SystemTime>,
}

/// Facts gathered while walking a service's modules, consumed when building
/// the final [`ServiceArchitecture`].
#[derive(Default)]
struct Collected {
    modules: Vec<ModuleNode>,
    edges: Vec<ModuleEdge>,
    build_texts: Vec<(String, String)>,
    detected_app_name: Option<String>,
    name_source: Option<String>,
    main_class: Option<String>,
    main_class_file: Option<String>,
    context_path: Option<String>,
    active_profiles: Vec<String>,
    config_files: Vec<String>,
    current_module_dir: PathBuf,
}

/// Collects Spring identity facts for an executable JAR or custom process service.
/// Returns the build tool label.
fn collect_plain(service: &Service, out: &mut Collected) -> String {
    let spring_meta = inspect_spring_config(&out.current_module_dir);
    if let Some(n) = spring_meta.app_name {
        out.detected_app_name = Some(n);
        out.name_source = Some("spring.application.name".into());
    }
    out.context_path = spring_meta.context_path;
    out.active_profiles = spring_meta.active_profiles;
    out.config_files = spring_meta.config_files;
    if service.kind == "java_jar" {
        "Executable JAR".into()
    } else {
        "Custom Process".into()
    }
}

/// Inspects a service's real identity, internal multi-module component dependency graph,
/// external middleware components, built JAR artifact, and reference directory tree.
/// Strictly read-only (never writes any file into the user's workspace).
pub fn inspect_service_architecture(
    service: &Service,
    project: Option<&Project>,
    sibling_services: &[Service],
    started_at: Option<SystemTime>,
) -> AppResult<ServiceArchitecture> {
    let svc_root = PathBuf::from(&service.root_dir);
    let svc_wd = if service.working_dir.trim().is_empty() {
        svc_root.clone()
    } else {
        PathBuf::from(&service.working_dir)
    };
    let tree_root = project
        .map(|p| PathBuf::from(&p.root_dir))
        .filter(|p| p.is_dir() && svc_root.starts_with(p))
        .unwrap_or_else(|| svc_root.clone());

    let ctx = InspectCtx {
        service,
        svc_root,
        svc_wd,
        tree_root,
        started_at,
    };
    let mut out = Collected {
        current_module_dir: ctx.svc_wd.clone(),
        ..Collected::default()
    };

    let build_tool_label = match service.kind.as_str() {
        "java_gradle" => collect_gradle(&ctx, &mut out),
        "java_maven" => collect_maven(&ctx, &mut out),
        "node" => collect_node(&ctx, &mut out),
        "python" => collect_python(&ctx, &mut out),
        "go" => collect_go(&ctx, &mut out),
        _ => collect_plain(service, &mut out),
    };

    let sibling_service_links = link_sibling_services(&ctx, sibling_services, &mut out);
    let InspectCtx {
        tree_root,
        started_at,
        ..
    } = ctx;
    let Collected {
        modules,
        edges,
        build_texts,
        detected_app_name,
        name_source,
        main_class,
        main_class_file,
        context_path,
        active_profiles,
        config_files,
        current_module_dir,
    } = out;

    let external_components = detect_external_components(
        &current_module_dir,
        &config_files,
        &build_texts,
        &service.kind,
    );
    let latest_artifact = find_latest_artifact(&current_module_dir, service, started_at);
    let architecture_pattern =
        infer_architecture_pattern(&service.kind, &modules, &current_module_dir);

    // Standalone subdirectory services (e.g., `repo/web-ui` without multi-module edges) should
    // scope their directory tree to the service's own folder instead of unrelated parent docs/scratch dirs.
    let single_subdir_service = modules.len() <= 1
        && edges.is_empty()
        && current_module_dir.is_dir()
        && current_module_dir != tree_root;
    let dir_tree_root = if single_subdir_service {
        current_module_dir.clone()
    } else {
        tree_root.clone()
    };

    let mut module_badges: HashMap<String, (String, bool)> = HashMap::new();
    for m in &modules {
        let rel = rel_display(Path::new(&m.abs_path), &dir_tree_root);
        let key = rel.trim_matches('/').to_ascii_lowercase();
        if !key.is_empty() && !key.starts_with("..") {
            module_badges.insert(key, (m.role_label.clone(), m.is_current));
        }
    }
    let directory_tree = build_directory_tree(&dir_tree_root, &module_badges, 3);

    Ok(ServiceArchitecture {
        service_id: service.id.clone(),
        detected_app_name,
        name_source,
        main_class,
        main_class_file,
        context_path,
        active_profiles,
        config_files,
        build_tool_label,
        architecture_pattern,
        root_dir: display_path(&dir_tree_root),
        modules,
        edges,
        external_components,
        directory_tree,
        latest_artifact,
        sibling_service_links,
    })
}

use std::collections::HashSet;
use std::fs;
use std::path::{Path, PathBuf};
use std::sync::OnceLock;

use regex::Regex;
use serde_json::Value;

use crate::error::{AppError, AppResult};
use crate::models::{ScanResult, ScannedServiceCandidate};

const IGNORED_DIRS: [&str; 17] = [
    "node_modules",
    ".git",
    "target",
    "build",
    "dist",
    "out",
    ".idea",
    ".vscode",
    ".gradle",
    ".mvn",
    "__pycache__",
    "vendor",
    "venv",
    "env",
    "site-packages",
    "htmlcov",
    "eggs",
];

pub(crate) fn normalize_path_key(path: &Path) -> String {
    let raw = fs::canonicalize(path)
        .unwrap_or_else(|_| path.to_path_buf())
        .to_string_lossy()
        .to_string();
    let stripped = raw.strip_prefix(r"\\?\").unwrap_or(&raw);
    #[cfg(windows)]
    {
        stripped.to_ascii_lowercase()
    }
    #[cfg(not(windows))]
    {
        stripped.to_string()
    }
}

pub(crate) fn display_path(path: &Path) -> String {
    let s = path.to_string_lossy().to_string();
    s.strip_prefix(r"\\?\").unwrap_or(&s).to_string()
}

pub(crate) fn is_ignored_dir(path: &Path) -> bool {
    path.file_name()
        .and_then(|n| n.to_str())
        .map(|name| {
            name.starts_with('.')
                || IGNORED_DIRS
                    .iter()
                    .any(|ign| ign.eq_ignore_ascii_case(name))
        })
        .unwrap_or(false)
}

mod entry;
mod go;
mod gradle;
mod jar;
mod maven;
mod node;
mod python;
mod spring;
#[cfg(test)]
mod tests;

pub(crate) use entry::{find_java_main_entry, JavaEntryPoint};
pub(crate) use go::{
    detect_go_framework, find_go_module_dir, go_config_files, go_direct_requires, go_service_name,
    parse_go_module_path,
};
pub(crate) use gradle::{
    gradle_boot_jar_disabled, gradle_has_application_plugin, gradle_has_boot_plugin,
    parse_gradle_archive_base_name, parse_gradle_includes, parse_gradle_project_dirs,
    parse_gradle_root_project_name, read_gradle_build_file, strip_gradle_comments,
};
pub(crate) use maven::{parse_pom_xml, ParsedPom};
pub(crate) use python::parse_pyproject_name;
pub(crate) use spring::{
    clean_config_scalar, extract_yaml_value, inspect_spring_config, resolve_real_java_service_name,
};

use go::{has_go_project_markers, scan_go_project};
use gradle::scan_gradle_root;
use jar::scan_jars_in_dir;
use maven::scan_maven_root;
use node::{scan_node_package, scan_node_workspace};
use python::{has_python_project_markers, scan_python_project};
use spring::detect_spring_port;

/// Scans a user-selected directory for runnable Node.js, Python, Go, Maven multi-module,
/// Gradle multi-project, and executable JAR services. Never writes any files into the scanned directory.
pub fn scan_directory(raw_path: &Path) -> AppResult<ScanResult> {
    if !raw_path.exists() || !raw_path.is_dir() {
        return Err(AppError::BadRequest(crate::tf!(
            "目录不存在或无法访问：{}",
            "Directory does not exist or is not accessible: {}",
            raw_path.display()
        )));
    }

    let root = fs::canonicalize(raw_path).unwrap_or_else(|_| raw_path.to_path_buf());
    let root_display = display_path(&root);
    let suggested_project_name = root
        .file_name()
        .and_then(|s| s.to_str())
        .filter(|s| !s.trim().is_empty())
        .unwrap_or_else(|| crate::i18n::tr("本地项目", "Local Project"))
        .to_string();

    let mut candidates: Vec<ScannedServiceCandidate> = Vec::new();
    let mut warnings: Vec<String> = Vec::new();
    let mut visited_maven: HashSet<String> = HashSet::new();
    let mut visited_gradle: HashSet<String> = HashSet::new();
    let mut visited_node: HashSet<String> = HashSet::new();
    let mut visited_python: HashSet<String> = HashSet::new();
    let mut visited_go: HashSet<String> = HashSet::new();
    let mut visited_jars: HashSet<String> = HashSet::new();

    // 1. Scan root directly
    if root.join("pom.xml").is_file() {
        scan_maven_root(
            &root,
            &mut candidates,
            &mut warnings,
            &mut visited_maven,
            &mut visited_jars,
        );
    }
    if root.join("settings.gradle").is_file()
        || root.join("settings.gradle.kts").is_file()
        || root.join("build.gradle").is_file()
        || root.join("build.gradle.kts").is_file()
    {
        scan_gradle_root(
            &root,
            &mut candidates,
            &mut warnings,
            &mut visited_gradle,
            &mut visited_jars,
        );
    }
    if root.join("package.json").is_file() || root.join("pnpm-workspace.yaml").is_file() {
        scan_node_workspace(&root, &root, &mut candidates, &mut visited_node);
    }
    if has_python_project_markers(&root) {
        scan_python_project(&root, &root, &mut candidates, &mut visited_python);
    }
    if has_go_project_markers(&root) {
        scan_go_project(&root, &root, &mut candidates, &mut visited_go);
    }
    scan_jars_in_dir(&root, &root, false, &mut candidates, &mut visited_jars);

    // 2. Scan 1-level subdirectories (handles full-stack repos with e.g. `backend/` + `frontend/`,
    //    `web-ui/`, `apps/*`, `packages/*`, `services/*`, etc.)
    let mut visited_scan_dirs: HashSet<String> = HashSet::new();
    visited_scan_dirs.insert(normalize_path_key(&root));
    if let Ok(entries) = fs::read_dir(&root) {
        let mut subdirs: Vec<PathBuf> = entries
            .flatten()
            .map(|e| e.path())
            .filter(|p| p.is_dir() && !is_ignored_dir(p))
            .collect();
        subdirs.sort();

        for sub in subdirs {
            let key = normalize_path_key(&sub);
            if !visited_scan_dirs.insert(key.clone()) {
                continue;
            }
            if sub.join("pom.xml").is_file() && !visited_maven.contains(&key) {
                scan_maven_root(
                    &sub,
                    &mut candidates,
                    &mut warnings,
                    &mut visited_maven,
                    &mut visited_jars,
                );
            }
            if (sub.join("settings.gradle").is_file()
                || sub.join("settings.gradle.kts").is_file()
                || sub.join("build.gradle").is_file()
                || sub.join("build.gradle.kts").is_file())
                && !visited_gradle.contains(&key)
            {
                scan_gradle_root(
                    &sub,
                    &mut candidates,
                    &mut warnings,
                    &mut visited_gradle,
                    &mut visited_jars,
                );
            }
            if (sub.join("package.json").is_file() || sub.join("pnpm-workspace.yaml").is_file())
                && !visited_node.contains(&key)
            {
                scan_node_workspace(&sub, &root, &mut candidates, &mut visited_node);
            }
            if has_python_project_markers(&sub) && !visited_python.contains(&key) {
                scan_python_project(&sub, &root, &mut candidates, &mut visited_python);
            }
            if has_go_project_markers(&sub) && !visited_go.contains(&key) {
                scan_go_project(&sub, &root, &mut candidates, &mut visited_go);
            }
            if let Some(name) = sub.file_name().and_then(|n| n.to_str()) {
                if matches!(
                    name.to_ascii_lowercase().as_str(),
                    "apps"
                        | "packages"
                        | "web"
                        | "clients"
                        | "frontend"
                        | "ui"
                        | "services"
                        | "backend"
                        | "agents"
                ) {
                    if let Ok(inner) = fs::read_dir(&sub) {
                        let mut inner_dirs: Vec<PathBuf> = inner
                            .flatten()
                            .map(|e| e.path())
                            .filter(|p| p.is_dir() && !is_ignored_dir(p))
                            .collect();
                        inner_dirs.sort();
                        for child in inner_dirs {
                            let child_key = normalize_path_key(&child);
                            if !visited_scan_dirs.insert(child_key.clone()) {
                                continue;
                            }
                            if child.join("package.json").is_file()
                                && !visited_node.contains(&child_key)
                            {
                                scan_node_package(
                                    &child,
                                    &root,
                                    &mut candidates,
                                    &mut visited_node,
                                );
                            }
                            if has_python_project_markers(&child)
                                && !visited_python.contains(&child_key)
                            {
                                scan_python_project(
                                    &child,
                                    &root,
                                    &mut candidates,
                                    &mut visited_python,
                                );
                            }
                            if has_go_project_markers(&child) && !visited_go.contains(&child_key) {
                                scan_go_project(&child, &root, &mut candidates, &mut visited_go);
                            }
                        }
                    }
                }
            }
        }
    }

    // Sort recommended candidates first, then by kind & name
    candidates.sort_by(|a, b| {
        b.recommended
            .cmp(&a.recommended)
            .then_with(|| a.kind.cmp(&b.kind))
            .then_with(|| a.name.cmp(&b.name))
    });

    Ok(ScanResult {
        suggested_project_name,
        root_dir: root_display,
        candidates,
        warnings,
    })
}

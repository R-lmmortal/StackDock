use std::collections::{HashMap, HashSet};
use std::env;
use std::fs;
use std::path::{Path, PathBuf};
use std::sync::OnceLock;

use regex::Regex;

use crate::models::{Project, ScannedServiceCandidate, Service, Toolchain, ToolchainUpsertIn};
use crate::process::probe::run as run_hidden_command;

pub(crate) mod android;
mod candidates;
mod conda;
mod discover;
mod go;
#[cfg(target_os = "macos")]
mod macos_path;
mod probe;
mod python;
#[cfg(test)]
mod tests;
mod version;
mod version_managers;

use candidates::{
    go_candidates, gradle_candidates, jdk_candidates, maven_candidates, node_candidates,
    python_candidates,
};
pub use conda::{conda_activation, conda_env_name, conda_env_vars, is_conda_env, link_conda_envs};
pub use discover::detect_local_toolchains;
pub use go::go_root_env;
use go::{go_executable_in_dir, read_go_version_file};
#[cfg(target_os = "macos")]
pub use macos_path::hydrate_macos_login_path;
use probe::normalize_home_dir;
pub use probe::probe_toolchain_path;
use python::detect_python_flavor;
pub(crate) use python::{explicit_python_home, python_homes_for_command};
pub use python::{
    find_local_python_venv, python_executable_in_dir, python_path_dirs, resolve_python_homes,
    PythonHome,
};
use version::detect_jdk_vendor;
pub use version::{
    extract_java_major_version, parse_go_version_output, parse_gradle_version_output,
    parse_java_version_output, parse_maven_version_output, parse_node_version_output,
    parse_python_version_output,
};
use version_managers::{managed_candidates, ManagerEnv};

#[derive(Debug, Clone, PartialEq, Eq)]
pub enum ResolutionSource {
    ServiceOverride,
    ProjectDefault,
    GlobalDefault,
    SystemPath,
}

#[derive(Debug, Clone)]
pub struct ResolvedToolchain {
    pub toolchain: Option<Toolchain>,
    pub source: ResolutionSource,
}

impl ResolvedToolchain {
    pub fn display_label(&self) -> Option<String> {
        self.toolchain.as_ref().map(|tc| {
            if tc.version.is_empty() || tc.name.contains(&tc.version) {
                tc.name.clone()
            } else {
                format!("{} ({})", tc.name, tc.version)
            }
        })
    }
}

/// Strictly resolves the effective JDK according to:
/// `service.jdk_id` > `project.default_jdk_id` > global default (`kind='jdk' && is_default`) > system PATH.
pub fn resolve_effective_jdk(
    service: &Service,
    project: Option<&Project>,
    toolchains: &[Toolchain],
) -> ResolvedToolchain {
    if let Some(ref svc_jdk_id) = service.jdk_id {
        if let Some(tc) = toolchains
            .iter()
            .find(|t| t.kind == "jdk" && &t.id == svc_jdk_id)
        {
            return ResolvedToolchain {
                toolchain: Some(tc.clone()),
                source: ResolutionSource::ServiceOverride,
            };
        }
    }

    if let Some(proj) = project {
        if let Some(ref proj_jdk_id) = proj.default_jdk_id {
            if let Some(tc) = toolchains
                .iter()
                .find(|t| t.kind == "jdk" && &t.id == proj_jdk_id)
            {
                return ResolvedToolchain {
                    toolchain: Some(tc.clone()),
                    source: ResolutionSource::ProjectDefault,
                };
            }
        }
    }

    if let Some(tc) = toolchains.iter().find(|t| t.kind == "jdk" && t.is_default) {
        return ResolvedToolchain {
            toolchain: Some(tc.clone()),
            source: ResolutionSource::GlobalDefault,
        };
    }

    ResolvedToolchain {
        toolchain: None,
        source: ResolutionSource::SystemPath,
    }
}

/// Node.js or Go for a service: `service.runtime_id` > project default > global default > PATH.
/// Python additionally considers virtual environments, see `resolve_python_homes`.
pub fn resolve_runtime(
    kind: &str,
    service: &Service,
    project: Option<&Project>,
    toolchains: &[Toolchain],
) -> ResolvedToolchain {
    let chosen = service
        .runtime_id
        .as_deref()
        .and_then(|id| toolchains.iter().find(|t| t.kind == kind && t.id == id));
    match chosen {
        Some(tc) => ResolvedToolchain {
            toolchain: Some(tc.clone()),
            source: ResolutionSource::ServiceOverride,
        },
        None => resolve_build_toolchain(kind, project, toolchains),
    }
}

/// Resolves project-level or global default Maven / Gradle / Node / Python / Go toolchain.
pub fn resolve_build_toolchain(
    kind: &str,
    project: Option<&Project>,
    toolchains: &[Toolchain],
) -> ResolvedToolchain {
    let proj_override_id = project.and_then(|p| match kind {
        "maven" => p.default_maven_id.as_deref(),
        "gradle" => p.default_gradle_id.as_deref(),
        "node" => p.default_node_id.as_deref(),
        "python" => p.default_python_id.as_deref(),
        "go" => p.default_go_id.as_deref(),
        _ => None,
    });

    if let Some(pid) = proj_override_id {
        if let Some(tc) = toolchains.iter().find(|t| t.kind == kind && t.id == pid) {
            return ResolvedToolchain {
                toolchain: Some(tc.clone()),
                source: ResolutionSource::ProjectDefault,
            };
        }
    }

    if let Some(tc) = toolchains.iter().find(|t| t.kind == kind && t.is_default) {
        return ResolvedToolchain {
            toolchain: Some(tc.clone()),
            source: ResolutionSource::GlobalDefault,
        };
    }

    ResolvedToolchain {
        toolchain: None,
        source: ResolutionSource::SystemPath,
    }
}

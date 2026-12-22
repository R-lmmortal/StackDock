use std::collections::{BTreeMap, BTreeSet, HashMap, HashSet};
use std::fs;
use std::path::{Component, Path, PathBuf};

use regex::Regex;
use serde::{Deserialize, Serialize};

use crate::db::{utc_now_iso, Database};
use crate::error::{AppError, AppResult};
use crate::models::{Project, ProjectCreateIn, Service, ServiceCreateIn, Toolchain, SERVICE_KINDS};
use crate::rescan::normalize_compare_path;
use crate::secrets::SecretStore;
use crate::workflow::{ReadinessProbe, Workflow};

pub const BUNDLE_SCHEMA_VERSION: u32 = 1;
const MAX_BUNDLE_FILE_BYTES: u64 = 4 * 1024 * 1024;

mod export;
mod import;
mod paths;
mod redact;
#[cfg(test)]
mod tests;
mod toolchains;

pub use export::export_project_bundle;
pub use import::{import_project_bundle, preview_project_bundle};
use paths::{relativize_path, validate_and_anchor_rel_path};
#[cfg(test)]
use redact::is_sensitive_env;
use redact::{parse_env_json_map, sanitize_env_map, secret_ref_regex};
use toolchains::{format_hint, make_toolchain_hint, match_local_toolchain};

#[derive(Debug, Clone, Serialize, Deserialize, PartialEq, Eq)]
pub struct BundleToolchainHint {
    pub kind: String,
    pub name: String,
    #[serde(default)]
    pub version: String,
}

#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct BundleProject {
    pub name: String,
    #[serde(default)]
    pub wait_for_port_ready: bool,
    #[serde(default)]
    pub notes: String,
    #[serde(default)]
    pub default_jdk: Option<BundleToolchainHint>,
    #[serde(default)]
    pub default_maven: Option<BundleToolchainHint>,
    #[serde(default)]
    pub default_gradle: Option<BundleToolchainHint>,
    #[serde(default)]
    pub default_node: Option<BundleToolchainHint>,
    #[serde(default)]
    pub default_python: Option<BundleToolchainHint>,
    #[serde(default)]
    pub default_go: Option<BundleToolchainHint>,
}

#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct BundleService {
    pub key: String,
    pub name: String,
    pub kind: String,
    #[serde(default)]
    pub root_rel: String,
    #[serde(default)]
    pub working_rel: String,
    #[serde(default)]
    pub module_name: String,
    pub command: String,
    #[serde(default)]
    pub pre_command: String,
    #[serde(default)]
    pub jdk: Option<BundleToolchainHint>,
    #[serde(default)]
    pub runtime: Option<BundleToolchainHint>,
    #[serde(default)]
    pub jvm_args: String,
    #[serde(default)]
    pub spring_profile: String,
    #[serde(default)]
    pub env: BTreeMap<String, String>,
    #[serde(default)]
    pub expected_port: Option<u16>,
    #[serde(default)]
    pub auto_start_order: i64,
    #[serde(default)]
    pub auto_build_before_start: bool,
    #[serde(default)]
    pub sort_order: i64,
}

#[derive(Debug, Clone, Serialize, Deserialize, Default)]
#[serde(default)]
pub struct BundleWorkflow {
    pub sets: BTreeMap<String, Vec<String>>,
    pub requires: BTreeMap<String, Vec<String>>,
    pub external: Vec<String>,
    pub environments: BTreeMap<String, BTreeMap<String, String>>,
    pub active: String,
    pub retries: BTreeMap<String, u8>,
    pub probes: BTreeMap<String, ReadinessProbe>,
}

#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct ProjectBundle {
    pub schema_version: u32,
    pub exported_at: String,
    #[serde(default)]
    pub app_version: String,
    pub project: BundleProject,
    pub services: Vec<BundleService>,
    #[serde(default)]
    pub workflow: BundleWorkflow,
}

#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct BundleExportReport {
    pub path: String,
    pub service_count: usize,
    pub set_count: usize,
    pub env_count: usize,
    pub redacted_keys: Vec<String>,
    pub warnings: Vec<String>,
}

#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct BundleToolchainMatch {
    pub target: String,
    pub kind: String,
    pub requested: String,
    pub matched_name: Option<String>,
}

#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct BundlePreviewService {
    pub name: String,
    pub kind: String,
    pub working_rel: String,
    pub command: String,
    pub expected_port: Option<u16>,
}

#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct BundleImportPreview {
    pub schema_version: u32,
    pub project_name: String,
    pub notes: String,
    pub service_count: usize,
    pub set_count: usize,
    pub env_count: usize,
    pub probe_count: usize,
    pub services: Vec<BundlePreviewService>,
    pub toolchain_matches: Vec<BundleToolchainMatch>,
    pub missing_secrets: Vec<String>,
    pub warnings: Vec<String>,
}

#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct BundleImportResult {
    pub project: Project,
    pub services: Vec<Service>,
    pub missing_secrets: Vec<String>,
    pub warnings: Vec<String>,
}

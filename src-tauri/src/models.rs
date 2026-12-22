use serde::{Deserialize, Deserializer, Serialize};

/// Distinguishes between an omitted JSON field (`None`), an explicit `null` (`Some(None)`),
/// and a concrete string value (`Some(Some(v))`).
pub fn deserialize_double_option<'de, T, D>(deserializer: D) -> Result<Option<Option<T>>, D::Error>
where
    T: Deserialize<'de>,
    D: Deserializer<'de>,
{
    Deserialize::deserialize(deserializer).map(Some)
}

pub const TOOLCHAIN_KINDS: [&str; 7] = ["jdk", "maven", "gradle", "node", "python", "go", "adb"];
pub const SERVICE_KINDS: [&str; 7] = [
    "node",
    "java_maven",
    "java_gradle",
    "java_jar",
    "python",
    "go",
    "custom",
];

#[derive(Debug, Clone, Serialize, Deserialize, PartialEq, Eq)]
pub struct Toolchain {
    pub id: String,
    pub kind: String,
    pub name: String,
    pub version: String,
    pub home_path: String,
    pub is_default: bool,
    pub created_at: String,
    pub updated_at: String,
}

#[derive(Debug, Clone, Deserialize)]
pub struct ToolchainUpsertIn {
    pub id: Option<String>,
    pub kind: String,
    pub name: String,
    #[serde(default)]
    pub version: String,
    pub home_path: String,
    #[serde(default)]
    pub is_default: Option<bool>,
}

#[derive(Debug, Clone, Serialize, Deserialize, PartialEq, Eq)]
pub struct Project {
    pub id: String,
    pub name: String,
    pub root_dir: String,
    pub default_jdk_id: Option<String>,
    pub default_maven_id: Option<String>,
    pub default_gradle_id: Option<String>,
    pub default_node_id: Option<String>,
    pub default_python_id: Option<String>,
    pub default_go_id: Option<String>,
    pub wait_for_port_ready: bool,
    pub notes: String,
    pub sort_order: i64,
    pub created_at: String,
    pub updated_at: String,
}

#[derive(Debug, Clone, Deserialize)]
pub struct ProjectCreateIn {
    pub name: String,
    #[serde(default)]
    pub root_dir: String,
    #[serde(default)]
    pub default_jdk_id: Option<String>,
    #[serde(default)]
    pub default_maven_id: Option<String>,
    #[serde(default)]
    pub default_gradle_id: Option<String>,
    #[serde(default)]
    pub default_node_id: Option<String>,
    #[serde(default)]
    pub default_python_id: Option<String>,
    #[serde(default)]
    pub default_go_id: Option<String>,
    #[serde(default)]
    pub wait_for_port_ready: bool,
    #[serde(default)]
    pub notes: String,
    #[serde(default)]
    pub sort_order: i64,
}

#[derive(Debug, Clone, Default, Deserialize)]
pub struct ProjectUpdateIn {
    pub name: Option<String>,
    pub root_dir: Option<String>,
    #[serde(default, deserialize_with = "deserialize_double_option")]
    pub default_jdk_id: Option<Option<String>>,
    #[serde(default, deserialize_with = "deserialize_double_option")]
    pub default_maven_id: Option<Option<String>>,
    #[serde(default, deserialize_with = "deserialize_double_option")]
    pub default_gradle_id: Option<Option<String>>,
    #[serde(default, deserialize_with = "deserialize_double_option")]
    pub default_node_id: Option<Option<String>>,
    #[serde(default, deserialize_with = "deserialize_double_option")]
    pub default_python_id: Option<Option<String>>,
    #[serde(default, deserialize_with = "deserialize_double_option")]
    pub default_go_id: Option<Option<String>>,
    pub wait_for_port_ready: Option<bool>,
    pub notes: Option<String>,
    pub sort_order: Option<i64>,
}

#[derive(Debug, Clone, Serialize, Deserialize, PartialEq, Eq)]
pub struct Service {
    pub id: String,
    pub project_id: String,
    pub name: String,
    pub kind: String,
    pub root_dir: String,
    pub working_dir: String,
    pub module_name: String,
    pub command: String,
    pub pre_command: String,
    pub jdk_id: Option<String>,
    /// Chosen Node.js, Python or Go toolchain. Ignored unless its kind matches the service.
    pub runtime_id: Option<String>,
    pub jvm_args: String,
    pub spring_profile: String,
    pub env_json: String,
    pub expected_port: Option<u16>,
    pub auto_start_order: i64,
    pub auto_build_before_start: bool,
    pub sort_order: i64,
    pub created_at: String,
    pub updated_at: String,
}

#[derive(Debug, Clone, Deserialize)]
pub struct ServiceCreateIn {
    pub project_id: String,
    pub name: String,
    pub kind: String,
    pub root_dir: String,
    #[serde(default)]
    pub working_dir: String,
    #[serde(default)]
    pub module_name: String,
    pub command: String,
    #[serde(default)]
    pub pre_command: String,
    #[serde(default)]
    pub jdk_id: Option<String>,
    #[serde(default)]
    pub runtime_id: Option<String>,
    #[serde(default)]
    pub jvm_args: String,
    #[serde(default)]
    pub spring_profile: String,
    #[serde(default = "default_env_json")]
    pub env_json: String,
    #[serde(default)]
    pub expected_port: Option<u16>,
    #[serde(default)]
    pub auto_start_order: i64,
    #[serde(default)]
    pub auto_build_before_start: bool,
    #[serde(default)]
    pub sort_order: i64,
}

fn default_env_json() -> String {
    "{}".to_string()
}

#[derive(Debug, Clone, Default, Deserialize)]
pub struct ServiceUpdateIn {
    pub project_id: Option<String>,
    pub name: Option<String>,
    pub kind: Option<String>,
    pub root_dir: Option<String>,
    pub working_dir: Option<String>,
    pub module_name: Option<String>,
    pub command: Option<String>,
    pub pre_command: Option<String>,
    #[serde(default, deserialize_with = "deserialize_double_option")]
    pub jdk_id: Option<Option<String>>,
    #[serde(default, deserialize_with = "deserialize_double_option")]
    pub runtime_id: Option<Option<String>>,
    pub jvm_args: Option<String>,
    pub spring_profile: Option<String>,
    pub env_json: Option<String>,
    #[serde(default, deserialize_with = "deserialize_double_option")]
    pub expected_port: Option<Option<u16>>,
    pub auto_start_order: Option<i64>,
    pub auto_build_before_start: Option<bool>,
    pub sort_order: Option<i64>,
}

#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct ScannedServiceCandidate {
    pub name: String,
    pub kind: String,
    pub root_dir: String,
    pub working_dir: String,
    pub module_name: String,
    pub command: String,
    pub pre_command: String,
    pub expected_port: Option<u16>,
    pub description: String,
    pub recommended: bool,
    /// Registered toolchain the project asks for, such as the conda environment it names.
    #[serde(default)]
    pub runtime_id: Option<String>,
}

#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct ScanResult {
    pub suggested_project_name: String,
    pub root_dir: String,
    pub candidates: Vec<ScannedServiceCandidate>,
    pub warnings: Vec<String>,
}

#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct LogEntry {
    pub seq: u64,
    pub ts: String,
    pub stream: String,
    pub level: String,
    pub text: String,
}

#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct LogBatchEvent {
    pub first_seq: u64,
    /// Older lines were dropped to stay within the buffer limits, not cleared by the user.
    #[serde(default)]
    pub evicted: bool,
    pub service_id: String,
    pub entries: Vec<LogEntry>,
}

#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct HealthSample {
    pub port: u16,
    pub http: bool,
    pub code: Option<u16>,
    pub latency_ms: u64,
    pub failures: u32,
    pub unhealthy: bool,
    pub reason: Option<String>,
    pub checked_at: String,
}

#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct ServiceRuntimeSnapshot {
    #[serde(default)]
    pub health: Option<HealthSample>,
    pub service_id: String,
    pub status: String,
    pub pid: Option<u32>,
    pub exit_code: Option<i32>,
    pub started_at: Option<String>,
    /// When this run became usable: its expected port is listened on or, without one, it first
    /// wrote output. Kept after a crash, to tell a failed launch from a later exit.
    #[serde(default)]
    pub ready_at: Option<String>,
    pub detected_urls: Vec<String>,
    pub detected_ports: Vec<u16>,
    pub resolved_jdk: Option<String>,
    /// Branch checked out when this run started; the directory may have moved on since.
    #[serde(default)]
    pub git_branch: Option<String>,
    pub is_prebuilding: bool,
    pub memory_mb: Option<f64>,
    pub cpu_percent: Option<f64>,
    pub process_count: u32,
    pub stale_kind: Option<String>,
    pub stale_reason: Option<String>,
}

impl ServiceRuntimeSnapshot {
    pub fn stopped(service_id: impl Into<String>) -> Self {
        Self {
            health: None,
            service_id: service_id.into(),
            status: "stopped".to_string(),
            pid: None,
            exit_code: None,
            started_at: None,
            ready_at: None,
            detected_urls: Vec::new(),
            detected_ports: Vec::new(),
            resolved_jdk: None,
            git_branch: None,
            is_prebuilding: false,
            memory_mb: None,
            cpu_percent: None,
            process_count: 0,
            stale_kind: None,
            stale_reason: None,
        }
    }
}

#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct ServiceMetricPoint {
    #[serde(default)]
    pub log_stats: ServiceLogStats,
    pub service_id: String,
    pub ts: String,
    pub memory_mb: Option<f64>,
    pub cpu_percent: Option<f64>,
    pub process_count: u32,
    pub stale_kind: Option<String>,
    pub stale_reason: Option<String>,
}

#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct ServiceTelemetryPoint {
    pub ts: String,
    pub memory_mb: f64,
    pub cpu_percent: f64,
    pub process_count: u32,
}

#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct ServiceProcessDetail {
    pub pid: u32,
    pub name: String,
    pub memory_mb: f64,
    pub is_root: bool,
}

#[derive(Debug, Clone, Serialize, Deserialize, Default)]
pub struct ServiceLogStats {
    pub total: usize,
    pub error_count: usize,
    pub warn_count: usize,
    pub info_count: usize,
}

#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct ServiceMonitorData {
    pub service_id: String,
    pub snapshot: ServiceRuntimeSnapshot,
    pub history: Vec<ServiceTelemetryPoint>,
    #[serde(default)]
    pub health_history: Vec<HealthSample>,
    pub processes: Vec<ServiceProcessDetail>,
    pub ports: Vec<PortEntry>,
    pub log_stats: ServiceLogStats,
    pub peak_memory_mb: Option<f64>,
    pub avg_memory_mb: Option<f64>,
    pub peak_cpu_percent: Option<f64>,
    pub tcp_latency_ms: Option<f64>,
}

#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct ModuleNode {
    pub id: String,
    pub name: String,
    pub rel_path: String,
    pub abs_path: String,
    pub role: String,
    pub role_label: String,
    pub is_current: bool,
    pub is_runnable: bool,
    pub main_class: Option<String>,
    pub source_files: u32,
    pub has_build_output: bool,
    pub modified_after_start: bool,
    pub last_modified_at: Option<String>,
    pub depends_on: Vec<String>,
}

#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct ModuleEdge {
    pub from: String,
    pub to: String,
    pub scope: String,
}

#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct ExternalComponent {
    pub kind: String,
    pub name: String,
    pub target: Option<String>,
    pub source: String,
}

#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct DirectoryNode {
    pub name: String,
    pub rel_path: String,
    pub abs_path: String,
    pub is_dir: bool,
    pub badge: Option<String>,
    pub highlight: bool,
    pub children: Vec<DirectoryNode>,
}

#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct ArtifactInfo {
    pub name: String,
    pub path: String,
    pub size_mb: f64,
    pub updated_at: String,
    pub is_newer_than_start: bool,
}

#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct ServiceArchitecture {
    pub service_id: String,
    pub detected_app_name: Option<String>,
    pub name_source: Option<String>,
    pub main_class: Option<String>,
    pub main_class_file: Option<String>,
    pub context_path: Option<String>,
    pub active_profiles: Vec<String>,
    pub config_files: Vec<String>,
    pub build_tool_label: String,
    pub architecture_pattern: String,
    pub root_dir: String,
    pub modules: Vec<ModuleNode>,
    pub edges: Vec<ModuleEdge>,
    pub external_components: Vec<ExternalComponent>,
    pub directory_tree: Vec<DirectoryNode>,
    pub latest_artifact: Option<ArtifactInfo>,
    pub sibling_service_links: Vec<String>,
}

#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct PortEntry {
    pub port: u16,
    pub protocol: String,
    pub local_addr: String,
    pub pid: u32,
    pub process_name: String,
    pub executable_path: String,
    pub managed_service_id: Option<String>,
    pub managed_service_name: Option<String>,
    pub expected_by_services: Vec<String>,
    pub is_self: bool,
}

#[derive(Debug, Clone, Deserialize)]
pub struct ServiceOrderItem {
    pub service_id: String,
    pub auto_start_order: i64,
}

#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct SecretEntryMeta {
    pub key: String,
    pub label: String,
    pub updated_at: String,
    pub backend: String,
}

#[derive(Debug, Clone, Deserialize)]
pub struct SecretSaveIn {
    pub key: String,
    #[serde(default)]
    pub label: String,
    pub value: String,
}

#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct ActivityLog {
    pub id: i64,
    pub level: String,
    pub category: String,
    pub message: String,
    pub created_at: String,
}

#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct Overview {
    pub total_projects: i64,
    pub total_services: i64,
    pub running_services: i64,
    pub crashed_services: i64,
    pub total_memory_mb: f64,
    pub total_jdks: i64,
    pub total_toolchains: i64,
    pub total_secrets: i64,
    pub app_version: String,
    pub data_dir: String,
    pub recent_logs: Vec<ActivityLog>,
}

#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct Settings {
    pub native_console: bool,
    pub log_theme: String,
    pub log_timestamps: bool,
    pub health: crate::process::HealthConfig,
    pub notifications: bool,
    pub theme: String,
    pub locale: String,
    pub close_to_tray: bool,
    pub auto_start: bool,
    pub start_minimized: bool,
    pub log_buffer_lines: usize,
    pub java_default_utf8: bool,
    /// Empty means the bundled Geist.
    pub ui_font: String,
    /// Empty means the bundled Geist Mono.
    pub code_font: String,
    pub ui_font_size: u32,
    pub log_font_size: u32,
    pub mcp_executable: Option<String>,
    pub mcp_enabled: bool,
    pub mcp_control: bool,
    pub data_dir: String,
    pub app_version: String,
}

#[derive(Debug, Clone, Default, Deserialize)]
pub struct SettingsUpdateIn {
    pub native_console: Option<bool>,
    pub log_theme: Option<String>,
    pub log_timestamps: Option<bool>,
    pub health: Option<crate::process::HealthConfig>,
    pub notifications: Option<bool>,
    pub theme: Option<String>,
    pub locale: Option<String>,
    pub close_to_tray: Option<bool>,
    pub auto_start: Option<bool>,
    pub start_minimized: Option<bool>,
    pub log_buffer_lines: Option<usize>,
    pub java_default_utf8: Option<bool>,
    pub ui_font: Option<String>,
    pub code_font: Option<String>,
    pub ui_font_size: Option<u32>,
    pub log_font_size: Option<u32>,
    pub mcp_enabled: Option<bool>,
    pub mcp_control: Option<bool>,
}

#[derive(Debug, Clone, PartialEq, Eq, Serialize)]
pub struct SystemFont {
    pub family: String,
    pub monospace: bool,
}

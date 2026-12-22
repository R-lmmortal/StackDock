// Shapes shared with the Rust side over Tauri IPC (see src-tauri/src/models.rs).
import type { LocaleSetting } from '../i18n';

export type ToolchainKind = 'jdk' | 'maven' | 'gradle' | 'node' | 'python' | 'go' | 'adb';
export type ServiceKind =
  | 'node'
  | 'java_maven'
  | 'java_gradle'
  | 'java_jar'
  | 'python'
  | 'go'
  | 'custom';
export type ServiceStatus = 'stopped' | 'starting' | 'running' | 'stopping' | 'crashed';
export type BuildAction =
  | 'prebuild'
  | 'clean'
  | 'refresh_deps'
  | 'package'
  | 'build_and_start'
  | 'build_and_restart'
  | 'refresh_and_restart';

export interface Toolchain {
  id: string;
  kind: ToolchainKind;
  name: string;
  version: string;
  home_path: string;
  is_default: boolean;
  created_at: string;
  updated_at: string;
}

export interface ToolchainUpsertIn {
  id?: string | null;
  kind: ToolchainKind;
  name: string;
  version?: string;
  home_path: string;
  is_default?: boolean;
}

export interface Project {
  id: string;
  name: string;
  root_dir: string;
  default_jdk_id: string | null;
  default_maven_id: string | null;
  default_gradle_id: string | null;
  default_node_id: string | null;
  default_python_id: string | null;
  default_go_id: string | null;
  wait_for_port_ready: boolean;
  notes: string;
  sort_order: number;
  created_at: string;
  updated_at: string;
}

export interface ProjectCreateIn {
  name: string;
  root_dir?: string;
  default_jdk_id?: string | null;
  default_maven_id?: string | null;
  default_gradle_id?: string | null;
  default_node_id?: string | null;
  default_python_id?: string | null;
  default_go_id?: string | null;
  wait_for_port_ready?: boolean;
  notes?: string;
  sort_order?: number;
}

export interface ProjectUpdateIn {
  name?: string;
  root_dir?: string;
  default_jdk_id?: string | null;
  default_maven_id?: string | null;
  default_gradle_id?: string | null;
  default_node_id?: string | null;
  default_python_id?: string | null;
  default_go_id?: string | null;
  wait_for_port_ready?: boolean;
  notes?: string;
  sort_order?: number;
}

export interface Service {
  id: string;
  project_id: string;
  name: string;
  kind: ServiceKind;
  root_dir: string;
  working_dir: string;
  module_name: string;
  command: string;
  pre_command: string;
  jdk_id: string | null;
  /** Chosen Node.js, Python or Go toolchain. */
  runtime_id: string | null;
  jvm_args: string;
  spring_profile: string;
  env_json: string;
  expected_port: number | null;
  auto_start_order: number;
  auto_build_before_start: boolean;
  sort_order: number;
  created_at: string;
  updated_at: string;
}

export interface ServiceCreateIn {
  project_id: string;
  name: string;
  kind: ServiceKind;
  root_dir: string;
  working_dir?: string;
  module_name?: string;
  command: string;
  pre_command?: string;
  jdk_id?: string | null;
  runtime_id?: string | null;
  jvm_args?: string;
  spring_profile?: string;
  env_json?: string;
  expected_port?: number | null;
  auto_start_order?: number;
  auto_build_before_start?: boolean;
  sort_order?: number;
}

export interface ServiceUpdateIn {
  project_id?: string;
  name?: string;
  kind?: ServiceKind;
  root_dir?: string;
  working_dir?: string;
  module_name?: string;
  command?: string;
  pre_command?: string;
  jdk_id?: string | null;
  runtime_id?: string | null;
  jvm_args?: string;
  spring_profile?: string;
  env_json?: string;
  expected_port?: number | null;
  auto_start_order?: number;
  auto_build_before_start?: boolean;
  sort_order?: number;
}

export interface ScannedServiceCandidate {
  name: string;
  kind: ServiceKind;
  root_dir: string;
  working_dir: string;
  module_name: string;
  command: string;
  pre_command: string;
  expected_port: number | null;
  description: string;
  recommended: boolean;
  runtime_id: string | null;
}

export interface ScanResult {
  suggested_project_name: string;
  root_dir: string;
  candidates: ScannedServiceCandidate[];
  warnings: string[];
}

export interface RescanFieldDiff {
  field: 'command' | 'pre_command' | 'expected_port' | string;
  current: string;
  scanned: string;
}

export interface RescanChangedItem {
  service_id: string;
  service_name: string;
  candidate: ScannedServiceCandidate;
  diffs: RescanFieldDiff[];
}

export interface RescanUnchangedItem {
  service_id: string;
  service_name: string;
  candidate: ScannedServiceCandidate;
}

export interface RescanMissingItem {
  service_id: string;
  service_name: string;
  kind: ServiceKind;
  module_name: string;
  working_dir: string;
  dir_exists: boolean;
  is_running: boolean;
}

export interface ProjectRescanResult {
  project_id: string;
  project_name: string;
  scan_dir: string;
  warnings: string[];
  added: ScannedServiceCandidate[];
  changed: RescanChangedItem[];
  unchanged: RescanUnchangedItem[];
  missing: RescanMissingItem[];
}

export interface BundleExportReport {
  path: string;
  service_count: number;
  set_count: number;
  env_count: number;
  redacted_keys: string[];
  warnings: string[];
}

export interface BundleToolchainMatch {
  target: string;
  kind: string;
  requested: string;
  matched_name: string | null;
}

export interface BundlePreviewService {
  name: string;
  kind: ServiceKind;
  working_rel: string;
  command: string;
  expected_port: number | null;
}

export interface BundleImportPreview {
  schema_version: number;
  project_name: string;
  notes: string;
  service_count: number;
  set_count: number;
  env_count: number;
  probe_count: number;
  services: BundlePreviewService[];
  toolchain_matches: BundleToolchainMatch[];
  missing_secrets: string[];
  warnings: string[];
}

export interface BundleImportResult {
  project: Project;
  services: Service[];
  missing_secrets: string[];
  warnings: string[];
}

export interface LogEntry {
  sourceId?: string;
  seq: number;
  ts: string;
  stream: 'stdout' | 'stderr' | 'system' | string;
  level: 'info' | 'warn' | 'error' | string;
  text: string;
}

export interface LogBatchEvent {
  first_seq?: number;
  /** Older lines were dropped to stay within the buffer limits. */
  evicted?: boolean;
  service_id: string;
  entries: LogEntry[];
}

export interface HealthConfig {
  enabled: boolean;
  interval_secs: number;
  timeout_ms: number;
  threshold: number;
}

export interface HealthSample {
  port: number;
  http: boolean;
  code: number | null;
  latency_ms: number;
  failures: number;
  unhealthy: boolean;
  reason: 'http' | 'listener' | 'timeout' | 'connection' | null;
  checked_at: string;
}

export interface LaunchPlan {
  ordered: boolean;
  tiers: Array<Array<{ id: string; dependency: boolean; issues: string[] }>>;
}

export interface LaunchProgress {
  project_id: string;
  tier: number;
  total: number;
  services: string[];
  /** Ids of the services in later tiers, not started yet. */
  queued: string[];
  waiting: string | null;
}

export interface Update {
  version: string;
  available: boolean;
  notes: string;
  url: string;
}

export interface ServiceRuntimeSnapshot {
  health?: HealthSample | null;
  log_stats?: ServiceLogStats;
  service_id: string;
  status: ServiceStatus;
  pid: number | null;
  exit_code: number | null;
  started_at: string | null;
  /** When this run became usable; kept after a crash. */
  ready_at?: string | null;
  detected_urls: string[];
  detected_ports: number[];
  resolved_jdk: string | null;
  git_branch: string | null;
  is_prebuilding: boolean;
  memory_mb: number | null;
  cpu_percent: number | null;
  process_count: number;
  stale_kind: string | null;
  stale_reason: string | null;
}

export interface ServiceMetricPoint {
  log_stats?: ServiceLogStats;
  service_id: string;
  ts: string;
  memory_mb: number | null;
  cpu_percent: number | null;
  process_count: number;
  stale_kind: string | null;
  stale_reason: string | null;
}

export interface ServiceTelemetryPoint {
  ts: string;
  memory_mb: number;
  cpu_percent: number;
  process_count: number;
}

export interface ServiceProcessDetail {
  pid: number;
  name: string;
  memory_mb: number;
  is_root: boolean;
}

export interface ServiceLogStats {
  total: number;
  error_count: number;
  warn_count: number;
  info_count: number;
}

export interface ServiceMonitorData {
  service_id: string;
  snapshot: ServiceRuntimeSnapshot;
  history: ServiceTelemetryPoint[];
  health_history: HealthSample[];
  processes: ServiceProcessDetail[];
  ports: PortEntry[];
  log_stats: ServiceLogStats;
  peak_memory_mb: number | null;
  avg_memory_mb: number | null;
  peak_cpu_percent: number | null;
  tcp_latency_ms: number | null;
}

export interface ModuleNode {
  id: string;
  name: string;
  rel_path: string;
  abs_path: string;
  role: string;
  role_label: string;
  is_current: boolean;
  is_runnable: boolean;
  main_class: string | null;
  source_files: number;
  has_build_output: boolean;
  modified_after_start: boolean;
  last_modified_at: string | null;
  depends_on: string[];
}

export interface ModuleEdge {
  from: string;
  to: string;
  scope: string;
}

export interface ExternalComponent {
  kind: string;
  name: string;
  target: string | null;
  source: string;
}

export interface DirectoryNode {
  name: string;
  rel_path: string;
  abs_path: string;
  is_dir: boolean;
  badge: string | null;
  highlight: boolean;
  children: DirectoryNode[];
}

export interface ArtifactInfo {
  name: string;
  path: string;
  size_mb: number;
  updated_at: string;
  is_newer_than_start: boolean;
}

export interface ServiceArchitecture {
  service_id: string;
  detected_app_name: string | null;
  name_source: string | null;
  main_class: string | null;
  main_class_file: string | null;
  context_path: string | null;
  active_profiles: string[];
  config_files: string[];
  build_tool_label: string;
  architecture_pattern: string;
  root_dir: string;
  modules: ModuleNode[];
  edges: ModuleEdge[];
  external_components: ExternalComponent[];
  directory_tree: DirectoryNode[];
  latest_artifact: ArtifactInfo | null;
  sibling_service_links: string[];
}

export interface PortEntry {
  port: number;
  protocol: string;
  local_addr: string;
  pid: number;
  process_name: string;
  executable_path: string;
  managed_service_id: string | null;
  managed_service_name: string | null;
  expected_by_services: string[];
  is_self: boolean;
}

export interface ServiceOrderItem {
  service_id: string;
  auto_start_order: number;
}

export interface SecretEntryMeta {
  key: string;
  label: string;
  updated_at: string;
  backend: string;
}

export interface ActivityLog {
  id: number;
  level: string;
  category: string;
  message: string;
  created_at: string;
}

export interface Overview {
  total_projects: number;
  total_services: number;
  running_services: number;
  crashed_services: number;
  total_memory_mb: number;
  total_jdks: number;
  total_toolchains: number;
  total_secrets: number;
  app_version: string;
  data_dir: string;
  recent_logs: ActivityLog[];
}

export interface ConsoleSettings {
  native_console: boolean;
  log_theme: 'auto' | 'light' | 'dark';
  log_timestamps: boolean;
}

export interface Settings extends ConsoleSettings {
  health: HealthConfig;
  notifications: boolean;
  theme: 'dark' | 'light' | 'auto' | string;
  locale: LocaleSetting | string;
  close_to_tray: boolean;
  auto_start: boolean;
  start_minimized: boolean;
  log_buffer_lines: number;
  java_default_utf8: boolean;
  /** Empty string means the bundled Geist / Geist Mono. */
  ui_font: string;
  code_font: string;
  ui_font_size: number;
  log_font_size: number;
  mcp_executable: string | null;
  mcp_enabled: boolean;
  mcp_control: boolean;
  data_dir: string;
  app_version: string;
}

export interface SettingsUpdateIn extends Partial<ConsoleSettings> {
  health?: HealthConfig;
  notifications?: boolean;
  theme?: 'dark' | 'light' | 'auto';
  locale?: LocaleSetting;
  close_to_tray?: boolean;
  auto_start?: boolean;
  start_minimized?: boolean;
  log_buffer_lines?: number;
  java_default_utf8?: boolean;
  ui_font?: string;
  code_font?: string;
  ui_font_size?: number;
  log_font_size?: number;
  mcp_enabled?: boolean;
  mcp_control?: boolean;
}

export interface SystemFont {
  family: string;
  monospace: boolean;
}

export interface ReadinessProbe {
  http_path: string;
  log_pattern: string;
}

export interface Workflow {
  sets: Record<string, string[]>;
  requires: Record<string, string[]>;
  environments: Record<string, Record<string, string>>;
  active: string;
  external: string[];
  retries: Record<string, number>;
  probes?: Record<string, ReadinessProbe>;
}

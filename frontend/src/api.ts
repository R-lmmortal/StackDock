/// <reference types="vite/client" />
import { invoke } from '@tauri-apps/api/core';
import { listen } from '@tauri-apps/api/event';
import { open as openDialog, save as saveDialog } from '@tauri-apps/plugin-dialog';
import { openUrl } from '@tauri-apps/plugin-opener';
import { t, type LocaleSetting } from './i18n';

export function isTauriRuntime(): boolean {
  return typeof window !== 'undefined' && '__TAURI_INTERNALS__' in window;
}

export type ToolchainKind = 'jdk' | 'maven' | 'gradle' | 'node' | 'python';
export type ServiceKind =
  | 'node'
  | 'java_maven'
  | 'java_gradle'
  | 'java_jar'
  | 'python'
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
  detected_urls: string[];
  detected_ports: number[];
  resolved_jdk: string | null;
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

export interface Settings {
  health: HealthConfig;
  notifications: boolean;
  theme: 'dark' | 'light' | string;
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
  data_dir: string;
  app_version: string;
}

export interface SettingsUpdateIn {
  health?: HealthConfig;
  notifications?: boolean;
  theme?: 'dark' | 'light';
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
}

export interface SystemFont {
  family: string;
  monospace: boolean;
}

// =============================================================================
// Browser Preview Fallback (only used outside Tauri desktop runtime)
// =============================================================================

export const previewBus = new EventTarget();
async function call<T>(cmd: string, args?: Record<string, unknown>): Promise<T> {
  if (!isTauriRuntime()) {
    if (import.meta.env.DEV) return (await import('./preview')).previewCall<T>(cmd, args);
    throw new Error(t('api.desktopOnly'));
  }
  try {
    return await invoke<T>(cmd, args);
  } catch (err) {
    throw new Error(
      typeof err === 'string' ? err : err instanceof Error ? err.message : String(err),
    );
  }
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

export const api = {
  checkUpdate: () => call<Update>('check_update'),
  getLaunchPlan: (project: string, name: string | null, check: boolean) =>
    call<LaunchPlan>('get_launch_plan', { project, name, check }),
  getLaunchProgress: () => call<LaunchProgress[]>('get_launch_progress'),
  getWorkflow: (project: string) => call<Workflow>('get_workflow', { project }),
  saveWorkflow: (project: string, workflow: Workflow) =>
    call<void>('save_workflow', { project, workflow }),
  runSet: (project: string, name: string, action: string) =>
    call<void>('run_set', { project, name, action }),
  diagnose: (id: string) => call<string[]>('diagnose_service', { id }),
  getOverview: () => call<Overview>('get_overview'),
  getSettings: () => call<Settings>('get_settings'),
  updateSettings: (input: SettingsUpdateIn) => call<Settings>('update_settings', { input }),
  listSystemFonts: () => call<SystemFont[]>('list_system_fonts'),
  clearActivityLogs: () => call<void>('clear_activity_logs'),
  openDataDir: () => call<void>('open_data_dir'),
  openPathInExplorer: (path: string) => call<void>('open_path_in_explorer', { path }),

  // Projects
  listProjects: () => call<Project[]>('list_projects'),
  createProject: (input: ProjectCreateIn) => call<Project>('create_project', { input }),
  updateProject: (id: string, input: ProjectUpdateIn) =>
    call<Project>('update_project', { id, input }),
  deleteProject: (id: string) => call<void>('delete_project', { id }),

  // Services & Scanner
  scanDirectory: (path: string) => call<ScanResult>('scan_directory', { path }),
  rescanProject: (projectId: string, overrideDir?: string | null) =>
    call<ProjectRescanResult>('rescan_project', {
      projectId,
      overrideDir: overrideDir ?? null,
    }),
  exportProjectBundle: (projectId: string, targetPath: string, redactSensitive = true) =>
    call<BundleExportReport>('export_project_bundle', {
      projectId,
      targetPath,
      redactSensitive,
    }),
  previewProjectBundle: (sourcePath: string) =>
    call<BundleImportPreview>('preview_project_bundle', { sourcePath }),
  importProjectBundle: (
    sourcePath: string,
    targetRootDir: string,
    projectNameOverride?: string | null,
  ) =>
    call<BundleImportResult>('import_project_bundle', {
      sourcePath,
      targetRootDir,
      projectNameOverride: projectNameOverride ?? null,
    }),
  listServices: (projectId?: string) =>
    call<Service[]>('list_services', projectId ? { projectId } : {}),
  createService: (input: ServiceCreateIn) => call<Service>('create_service', { input }),
  batchCreateServices: (inputs: ServiceCreateIn[]) =>
    call<Service[]>('batch_create_services', { inputs }),
  updateService: (id: string, input: ServiceUpdateIn) =>
    call<Service>('update_service', { id, input }),
  deleteService: (id: string) => call<void>('delete_service', { id }),
  updateServiceOrders: (orders: ServiceOrderItem[]) =>
    call<void>('update_service_orders', { orders }),

  // Process control & Logs
  startService: (id: string) => call<ServiceRuntimeSnapshot>('start_service', { id }),
  stopService: (id: string) => call<ServiceRuntimeSnapshot>('stop_service', { id }),
  restartService: (id: string) => call<ServiceRuntimeSnapshot>('restart_service', { id }),
  runServicePrebuild: (id: string) => call<ServiceRuntimeSnapshot>('run_service_prebuild', { id }),
  runServiceBuildAction: (id: string, action: BuildAction) =>
    call<ServiceRuntimeSnapshot>('run_service_build_action', { id, action }),
  startProject: (projectId: string, waitForReady?: boolean) =>
    call<ServiceRuntimeSnapshot[]>('start_project', {
      projectId,
      waitForReady: waitForReady ?? null,
    }),
  stopProject: (projectId: string) => call<ServiceRuntimeSnapshot[]>('stop_project', { projectId }),
  stopAllServices: () => call<void>('stop_all_services'),
  getRuntimeSnapshots: () => call<ServiceRuntimeSnapshot[]>('get_runtime_snapshots'),
  getServiceLogs: (serviceId: string, limit?: number) =>
    call<LogEntry[]>('get_service_logs', { serviceId, limit }),
  watchLogs: (cursors: Record<string, number>) => call<void>('watch_logs', { cursors }),
  clearServiceLogs: (serviceId: string) => call<number>('clear_service_logs', { serviceId }),
  exportServiceLogs: (serviceId: string, targetPath: string, stripAnsi = true) =>
    call<number>('export_service_logs', { serviceId, targetPath, stripAnsi }),
  inspectServiceArchitecture: (serviceId: string) =>
    call<ServiceArchitecture>('inspect_service_architecture', { serviceId }),
  getServiceMonitor: (serviceId: string) =>
    call<ServiceMonitorData>('get_service_monitor', { serviceId }),

  // Port Radar
  scanListeningPorts: () => call<PortEntry[]>('scan_listening_ports'),
  killPortProcess: (pid: number) => call<void>('kill_port_process', { pid }),

  // Toolchains
  listToolchains: (kind?: ToolchainKind) =>
    call<Toolchain[]>('list_toolchains', kind ? { kind } : {}),
  detectToolchains: () => call<Toolchain[]>('detect_toolchains'),
  upsertToolchain: (input: ToolchainUpsertIn) => call<Toolchain>('upsert_toolchain', { input }),
  setDefaultToolchain: (id: string) => call<Toolchain>('set_default_toolchain', { id }),
  deleteToolchain: (id: string) => call<void>('delete_toolchain', { id }),

  // Secrets
  listSecrets: () => call<SecretEntryMeta[]>('list_secrets'),
  saveSecret: (input: { key: string; label?: string; value: string }) =>
    call<SecretEntryMeta>('save_secret', { input }),
  revealSecret: (key: string) => call<string>('reveal_secret', { key }),
  deleteSecret: (key: string) => call<void>('delete_secret', { key }),
};

export async function pickDirectory(title = t('api.pickDirDefault')): Promise<string | null> {
  if (!isTauriRuntime()) {
    return null;
  }
  const selected = await openDialog({
    directory: true,
    multiple: false,
    title,
  });
  return typeof selected === 'string' ? selected : null;
}

export async function pickSaveLogPath(defaultFileName: string): Promise<string | null> {
  if (!isTauriRuntime()) {
    return null;
  }
  const selected = await saveDialog({
    title: t('api.saveLogTitle'),
    defaultPath: defaultFileName,
    filters: [
      { name: t('api.logFileFilter'), extensions: ['log'] },
      { name: t('api.txtFileFilter'), extensions: ['txt'] },
    ],
  });
  return typeof selected === 'string' ? selected : null;
}

export async function pickSaveBundlePath(defaultFileName: string): Promise<string | null> {
  if (!isTauriRuntime()) {
    return null;
  }
  const selected = await saveDialog({
    title: t('api.saveBundleTitle'),
    defaultPath: defaultFileName,
    filters: [{ name: t('api.bundleFileFilter'), extensions: ['json'] }],
  });
  return typeof selected === 'string' ? selected : null;
}

export async function pickOpenBundlePath(): Promise<string | null> {
  if (!isTauriRuntime()) {
    return null;
  }
  const selected = await openDialog({
    directory: false,
    multiple: false,
    title: t('api.openBundleTitle'),
    filters: [{ name: t('api.bundleFileFilter'), extensions: ['json'] }],
  });
  return typeof selected === 'string' ? selected : null;
}

export async function openExternalUrl(url: string): Promise<void> {
  if (isTauriRuntime()) {
    await openUrl(url);
  } else {
    window.open(url, '_blank', 'noopener,noreferrer');
  }
}

export async function subscribeStateChanged(onChange: (kind: string) => void): Promise<() => void> {
  if (!isTauriRuntime()) {
    const handler = () => onChange('all');
    previewBus.addEventListener('state-changed', handler);
    return () => previewBus.removeEventListener('state-changed', handler);
  }
  return listen<{ kind: string }>('state-changed', (e) => onChange(e.payload.kind));
}

/** An ordered start runs in the background, so its failure arrives as an event. */
export async function subscribeProjectStartFailed(
  onFailed: (message: string) => void,
): Promise<() => void> {
  if (!isTauriRuntime()) return () => {};
  return listen<string>('project-start-failed', (e) => onFailed(e.payload));
}

export async function subscribeLaunchProgress(onChange: () => void): Promise<() => void> {
  if (!isTauriRuntime()) return () => {};
  return listen('launch-progress', onChange);
}

export async function subscribeServiceStatus(
  onStatus: (snap: ServiceRuntimeSnapshot) => void,
): Promise<() => void> {
  if (!isTauriRuntime()) {
    const handler = (e: Event) => onStatus((e as CustomEvent<ServiceRuntimeSnapshot>).detail);
    previewBus.addEventListener('service-status', handler);
    return () => previewBus.removeEventListener('service-status', handler);
  }
  return listen<ServiceRuntimeSnapshot>('service-status', (e) => onStatus(e.payload));
}

export async function subscribeServiceLogsBatch(
  onBatch: (batch: LogBatchEvent) => void,
): Promise<() => void> {
  if (!isTauriRuntime()) {
    const handler = (e: Event) => onBatch((e as CustomEvent<LogBatchEvent>).detail);
    previewBus.addEventListener('service-logs-batch', handler);
    return () => previewBus.removeEventListener('service-logs-batch', handler);
  }
  return listen<LogBatchEvent>('service-logs-batch', (e) => onBatch(e.payload));
}

export async function subscribeServiceMetrics(
  onMetrics: (points: ServiceMetricPoint[]) => void,
): Promise<() => void> {
  if (!isTauriRuntime()) {
    const handler = (e: Event) => onMetrics((e as CustomEvent<ServiceMetricPoint[]>).detail);
    previewBus.addEventListener('service-metrics', handler);
    return () => previewBus.removeEventListener('service-metrics', handler);
  }
  return listen<ServiceMetricPoint[]>('service-metrics', (e) => onMetrics(e.payload));
}

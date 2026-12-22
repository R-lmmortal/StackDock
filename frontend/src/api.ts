/// <reference types="vite/client" />
import { invoke } from '@tauri-apps/api/core';
import { t } from './i18n';
import { isTauriRuntime } from './api/runtime';
import type {
  BuildAction,
  BundleExportReport,
  BundleImportPreview,
  BundleImportResult,
  LaunchPlan,
  LaunchProgress,
  LogEntry,
  Overview,
  PortEntry,
  Project,
  ProjectCreateIn,
  ProjectRescanResult,
  ProjectUpdateIn,
  ScanResult,
  SecretEntryMeta,
  Service,
  ServiceArchitecture,
  ServiceCreateIn,
  ServiceMonitorData,
  ServiceOrderItem,
  ServiceRuntimeSnapshot,
  ServiceUpdateIn,
  Settings,
  SettingsUpdateIn,
  SystemFont,
  Toolchain,
  ToolchainKind,
  ToolchainUpsertIn,
  Update,
  Workflow,
} from './api/types';

export * from './api/types';
export { isTauriRuntime, previewBus } from './api/runtime';
export {
  openExternalUrl,
  pickDirectory,
  pickOpenBundlePath,
  pickSaveBundlePath,
  pickSaveLogPath,
} from './api/dialogs';
export {
  subscribeLaunchProgress,
  subscribeProjectStartFailed,
  subscribeServiceLogsBatch,
  subscribeServiceMetrics,
  subscribeServiceStatus,
  subscribeStateChanged,
} from './api/events';

// =============================================================================
// Browser Preview Fallback (only used outside Tauri desktop runtime)
// =============================================================================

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
  listGitBranches: () => call<Record<string, string>>('list_git_branches'),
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

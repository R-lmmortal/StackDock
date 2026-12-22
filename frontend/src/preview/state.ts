import type {
  LaunchProgress,
  Toolchain,
  Project,
  Service,
  LogEntry,
  LogBatchEvent,
  ServiceRuntimeSnapshot,
  SecretEntryMeta,
  ActivityLog,
  Settings,
  Workflow,
} from '../api';
import { previewBus } from '../api';
import { getLocaleSetting, t, type LocaleSetting } from '../i18n';
export const workflows = new Map<string, Workflow>();
export const nowIso = () => new Date().toISOString();

export const previewState: {
  health: Settings['health'];
  notifications: boolean;
  theme: 'dark' | 'light' | 'auto';
  locale: LocaleSetting;
  close_to_tray: boolean;
  auto_start: boolean;
  start_minimized: boolean;
  log_buffer_lines: number;
  java_default_utf8: boolean;
  appearance: Pick<Settings, 'ui_font' | 'code_font' | 'ui_font_size' | 'log_font_size'>;
  toolchains: Toolchain[];
  projects: Project[];
  services: Service[];
  snapshots: Map<string, ServiceRuntimeSnapshot>;
  serviceLogs: Map<string, LogEntry[]>;
  secrets: Map<string, { meta: SecretEntryMeta; value: string }>;
  activity: ActivityLog[];
  launches: LaunchProgress[];
  nextLogId: number;
  nextSeq: number;
} = {
  health: { enabled: false, interval_secs: 15, timeout_ms: 2000, threshold: 3 },
  notifications: false,
  theme: 'dark',
  locale: getLocaleSetting(),
  close_to_tray: true,
  auto_start: false,
  start_minimized: true,
  log_buffer_lines: 3000,
  java_default_utf8: true,
  appearance: { ui_font: '', code_font: '', ui_font_size: 13, log_font_size: 12 },
  toolchains: [
    {
      id: 'tc-jdk-21',
      kind: 'jdk',
      name: 'JDK 21 (Temurin)',
      version: '21.0.5',
      home_path: 'C:\\Users\\dev\\.jdks\\temurin-21.0.5',
      is_default: true,
      created_at: nowIso(),
      updated_at: nowIso(),
    },
    {
      id: 'tc-jdk-8',
      kind: 'jdk',
      name: 'JDK 8 (Corretto)',
      version: '1.8.0_412',
      home_path: 'C:\\Users\\dev\\.jdks\\corretto-1.8.0_412',
      is_default: false,
      created_at: nowIso(),
      updated_at: nowIso(),
    },
    {
      id: 'tc-python',
      kind: 'python',
      name: 'Python 3.12.7',
      version: '3.12.7',
      home_path: 'C:\\Python312',
      is_default: true,
      created_at: nowIso(),
      updated_at: nowIso(),
    },
    {
      id: 'tc-conda-shop',
      kind: 'python',
      name: 'Python 3.11.9 (Conda: shop)',
      version: '3.11.9',
      home_path: 'D:\\miniforge3\\envs\\shop',
      is_default: false,
      created_at: nowIso(),
      updated_at: nowIso(),
    },
    {
      id: 'tc-node-20',
      kind: 'node',
      name: 'Node.js v20.18.0',
      version: '20.18.0',
      home_path: 'C:\\nodejs\\v20.18.0',
      is_default: true,
      created_at: nowIso(),
      updated_at: nowIso(),
    },
  ],
  projects: [
    {
      id: 'proj-mall',
      name: t('preview.projectName'),
      root_dir: 'E:\\work\\mall-stack',
      default_jdk_id: 'tc-jdk-21',
      default_maven_id: null,
      default_gradle_id: null,
      default_node_id: null,
      default_python_id: null,
      default_go_id: null,
      wait_for_port_ready: true,
      notes: t('preview.projectNotes'),
      sort_order: 0,
      created_at: nowIso(),
      updated_at: nowIso(),
    },
  ],
  services: [
    {
      id: 'svc-web',
      project_id: 'proj-mall',
      name: 'admin-web',
      kind: 'node',
      root_dir: 'E:\\work\\mall-stack\\admin-web',
      working_dir: 'E:\\work\\mall-stack\\admin-web',
      module_name: 'admin-web',
      command: 'pnpm run dev',
      pre_command: 'pnpm install',
      jdk_id: null,
      runtime_id: null,
      jvm_args: '',
      spring_profile: '',
      env_json: '{}',
      expected_port: 5173,
      auto_start_order: 2,
      auto_build_before_start: false,
      sort_order: 0,
      created_at: nowIso(),
      updated_at: nowIso(),
    },
    {
      id: 'svc-gw',
      project_id: 'proj-mall',
      name: 'mall-gateway',
      kind: 'java_maven',
      root_dir: 'E:\\work\\mall-stack\\backend',
      working_dir: 'E:\\work\\mall-stack\\backend',
      module_name: 'gateway',
      command: 'mvnw.cmd -pl gateway spring-boot:run',
      pre_command: 'mvnw.cmd -pl gateway -am install -DskipTests',
      jdk_id: null,
      runtime_id: null,
      jvm_args: '-Xmx512m',
      spring_profile: 'dev',
      env_json: '{}',
      expected_port: 8080,
      auto_start_order: 0,
      auto_build_before_start: false,
      sort_order: 1,
      created_at: nowIso(),
      updated_at: nowIso(),
    },
    {
      id: 'svc-legacy',
      project_id: 'proj-mall',
      name: 'legacy-billing',
      kind: 'java_maven',
      root_dir: 'E:\\work\\mall-stack\\backend',
      working_dir: 'E:\\work\\mall-stack\\backend',
      module_name: 'services/billing',
      command: 'mvnw.cmd -pl services/billing spring-boot:run',
      pre_command: 'mvnw.cmd -pl services/billing -am install -DskipTests',
      jdk_id: 'tc-jdk-8',
      runtime_id: null,
      jvm_args: '-Xmx512m',
      spring_profile: 'local',
      env_json: '{}',
      expected_port: 8085,
      auto_start_order: 1,
      auto_build_before_start: false,
      sort_order: 2,
      created_at: nowIso(),
      updated_at: nowIso(),
    },
  ],
  snapshots: new Map(),
  serviceLogs: new Map(),
  secrets: new Map(),
  activity: [
    {
      id: 1,
      level: 'info',
      category: 'system',
      message: t('preview.readyActivity'),
      created_at: nowIso(),
    },
  ],
  launches: [],
  nextLogId: 2,
  nextSeq: 1,
};

export function emitPreview(event: string, detail?: unknown) {
  previewBus.dispatchEvent(new CustomEvent(event, { detail }));
}

export function pushPreviewActivity(level: string, category: string, message: string) {
  previewState.activity.unshift({
    id: previewState.nextLogId++,
    level,
    category,
    message,
    created_at: nowIso(),
  });
}

export function pushPreviewServiceLog(
  service_id: string,
  stream: string,
  level: string,
  text: string,
) {
  const entry: LogEntry = {
    seq: previewState.nextSeq++,
    ts: nowIso(),
    stream,
    level,
    text,
  };
  const arr = previewState.serviceLogs.get(service_id) ?? [];
  arr.push(entry);
  previewState.serviceLogs.set(service_id, arr.slice(-previewState.log_buffer_lines));
  emitPreview('service-logs-batch', {
    service_id,
    entries: [entry],
    evicted: arr.length > previewState.log_buffer_lines,
  } satisfies LogBatchEvent);
}

export type PreviewHandlers = Record<
  string,
  (ctx: {
    args?: Record<string, unknown>;
    now: string;
    previewCall: <T>(cmd: string, args?: Record<string, unknown>) => Promise<T>;
  }) => unknown
>;

import type { ServiceRuntimeSnapshot, PortEntry, ServiceOrderItem } from '../api';
import { previewState, emitPreview, pushPreviewServiceLog } from './state';
import type { PreviewHandlers } from './state';
import { FAILING_SERVICE } from './scenarios';
import { t } from '../i18n';
const timers = new Map<string, ReturnType<typeof setTimeout>[]>();

function cancelLaunch(id: string) {
  timers.get(id)?.forEach(clearTimeout);
  timers.delete(id);
}

function listeningLine(kind: string | undefined, port: number): string {
  switch (kind) {
    case 'node':
      return `  \x1b[32m➜\x1b[0m  Local:   \x1b[36mhttp://localhost:${port}/\x1b[0m`;
    case 'python':
      return `\x1b[32mINFO\x1b[0m:     Uvicorn running on \x1b[36mhttp://127.0.0.1:${port}\x1b[0m (Press CTRL+C to quit)`;
    case 'go':
      return `[GIN-debug] Listening and serving HTTP on :${port}`;
    default:
      return `\x1b[32mINFO\x1b[0m Tomcat started on port(s): ${port} (http)`;
  }
}

export const runtime: PreviewHandlers = {
  /** Plays a launch: optional build, first output, then the port opens or the service fails. */
  run_service_build_action({ args, now }) {
    const id = args?.id as string;
    const svc = previewState.services.find((s) => s.id === id);
    const java = svc?.kind.startsWith('java_') ?? false;
    const port = svc?.expected_port ?? null;
    const build = String(args?.action ?? 'start') !== 'start';
    let snap: ServiceRuntimeSnapshot = {
      service_id: id,
      status: 'starting',
      pid: Math.floor(10000 + Math.random() * 20000),
      exit_code: null,
      started_at: now,
      ready_at: null,
      detected_urls: [],
      detected_ports: [],
      resolved_jdk: java ? 'JDK 21 (21.0.5)' : null,
      git_branch: 'main',
      is_prebuilding: build,
      memory_mb: null,
      cpu_percent: null,
      process_count: 1,
      stale_kind: null,
      stale_reason: null,
    };
    const apply = (patch: Partial<ServiceRuntimeSnapshot>) => {
      snap = { ...snap, ...patch };
      previewState.snapshots.set(id, snap);
      emitPreview('service-status', snap);
    };
    const log = (stream: string, level: string, text: string) =>
      pushPreviewServiceLog(id, stream, level, text);

    cancelLaunch(id);
    apply({});
    log('system', 'info', t('preview.startLog', { name: svc?.name ?? id, pid: snap.pid ?? 0 }));
    const offset = build ? 1800 : 0;
    const at = (ms: number, run: () => void) => setTimeout(run, offset + ms);
    timers.set(id, [
      at(0, () => apply({ is_prebuilding: false, started_at: new Date().toISOString() })),
      at(400, () => {
        log('stdout', 'info', java ? 'Starting application using Java 21.0.5' : 'booting…');
        const memory_mb = java ? 246.5 : 88.2;
        apply({ status: 'running', memory_mb, cpu_percent: java ? 3.4 : 1.2, process_count: 2 });
        if (!port) apply({ ready_at: new Date().toISOString() });
      }),
      at(java ? 3200 : 1500, () => {
        if (id === FAILING_SERVICE) {
          log('stderr', 'error', 'APPLICATION FAILED TO START');
          log('stderr', 'error', `Web server failed to start. Port ${port} was already in use.`);
          log('system', 'error', '✖ exit=1');
          apply({ status: 'crashed', pid: null, exit_code: 1, memory_mb: null, cpu_percent: null });
        } else if (port) {
          log('stdout', 'info', listeningLine(svc?.kind, port));
          apply({
            ready_at: new Date().toISOString(),
            detected_urls: [`http://localhost:${port}/`],
            detected_ports: [port],
          });
        }
        emitPreview('state-changed');
      }),
    ]);
    emitPreview('state-changed');
    return snap;
  },
  stop_service({ args }) {
    const id = args?.id as string;
    cancelLaunch(id);
    const snap: ServiceRuntimeSnapshot = {
      service_id: id,
      status: 'stopped',
      pid: null,
      exit_code: 0,
      started_at: null,
      detected_urls: [],
      detected_ports: [],
      resolved_jdk: null,
      git_branch: null,
      is_prebuilding: false,
      memory_mb: null,
      cpu_percent: null,
      process_count: 0,
      stale_kind: null,
      stale_reason: null,
    };
    previewState.snapshots.set(id, snap);
    pushPreviewServiceLog(id, 'system', 'info', t('preview.stopLog'));
    emitPreview('service-status', snap);
    emitPreview('state-changed');
    return snap;
  },
  async stop_all_services({ previewCall }) {
    for (const { service_id, status } of [...previewState.snapshots.values()]) {
      if (status === 'running' || status === 'starting') {
        await previewCall('stop_service', { id: service_id });
      }
    }
    return undefined;
  },
  get_runtime_snapshots() {
    return Array.from(previewState.snapshots.values());
  },
  list_git_branches() {
    // The Node service has moved on, to show a branch switched after launch.
    return Object.fromEntries(
      previewState.services.map((s) => [s.id, s.kind === 'node' ? 'feature/checkout' : 'main']),
    );
  },
  get_service_logs({ args }) {
    const sid = args?.serviceId as string;
    return [...(previewState.serviceLogs.get(sid) ?? [])];
  },
  clear_service_logs({ args }) {
    const sid = args?.serviceId as string;
    previewState.serviceLogs.set(sid, []);
    return undefined;
  },
  update_service_orders({ args }) {
    const orders = (args?.orders as ServiceOrderItem[]) ?? [];
    for (const item of orders) {
      const svc = previewState.services.find((s) => s.id === item.service_id);
      if (svc) svc.auto_start_order = item.auto_start_order;
    }
    emitPreview('state-changed');
    return undefined;
  },
  export_service_logs({ args }) {
    const sid = args?.serviceId as string;
    const entries = previewState.serviceLogs.get(sid) ?? [];
    return entries.length;
  },
  scan_listening_ports() {
    const list: PortEntry[] = [
      {
        port: 8080,
        protocol: 'TCP',
        local_addr: '0.0.0.0',
        pid: 19420,
        process_name: 'java.exe',
        executable_path: 'C:\\Users\\dev\\.jdks\\temurin-21.0.5\\bin\\java.exe',
        managed_service_id: null,
        managed_service_name: null,
        expected_by_services: ['mall-gateway'],
        is_self: false,
      },
      {
        port: 5173,
        protocol: 'TCP',
        local_addr: '127.0.0.1',
        pid: 18216,
        process_name: 'node.exe',
        executable_path: 'C:\\Program Files\\nodejs\\node.exe',
        managed_service_id: 'svc-web',
        managed_service_name: 'admin-web',
        expected_by_services: ['admin-web'],
        is_self: false,
      },
    ];
    return list;
  },
  kill_port_process() {
    return undefined;
  },
};

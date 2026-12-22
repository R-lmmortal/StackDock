import type { ServiceRuntimeSnapshot, PortEntry, ServiceOrderItem } from '../api';
import { previewState, emitPreview, pushPreviewServiceLog } from './state';
import type { PreviewHandlers } from './state';
import { t } from '../i18n';
export const runtime: PreviewHandlers = {
  run_service_build_action({ args, now }) {
    const id = args?.id as string;
    const svc = previewState.services.find((s) => s.id === id);
    const port =
      svc?.expected_port ?? (svc?.kind === 'node' ? 5173 : svc?.kind === 'python' ? 8000 : 8080);
    const snap: ServiceRuntimeSnapshot = {
      service_id: id,
      status: 'running',
      pid: Math.floor(10000 + Math.random() * 20000),
      exit_code: null,
      started_at: now,
      detected_urls: [`http://localhost:${port}`],
      detected_ports: [port],
      resolved_jdk: svc?.kind.startsWith('java_') ? 'JDK 21 (21.0.5)' : null,
      git_branch: 'main',
      is_prebuilding: false,
      memory_mb: svc?.kind.startsWith('java_') ? 246.5 : 88.2,
      cpu_percent: svc?.kind.startsWith('java_') ? 3.4 : 1.2,
      process_count: 2,
      stale_kind: null,
      stale_reason: null,
    };
    previewState.snapshots.set(id, snap);
    pushPreviewServiceLog(
      id,
      'system',
      'info',
      t('preview.startLog', { name: svc?.name ?? id, pid: snap.pid ?? 0 }),
    );
    pushPreviewServiceLog(
      id,
      'stdout',
      'info',
      svc?.kind === 'node'
        ? `  \x1b[32m➜\x1b[0m  Local:   \x1b[36mhttp://localhost:${port}/\x1b[0m`
        : svc?.kind === 'python'
          ? `\x1b[32mINFO\x1b[0m:     Uvicorn running on \x1b[36mhttp://127.0.0.1:${port}\x1b[0m (Press CTRL+C to quit)`
          : svc?.kind === 'go'
            ? `[GIN-debug] Listening and serving HTTP on :${port}`
            : `\x1b[32mINFO\x1b[0m Tomcat started on port(s): ${port} (http)`,
    );
    emitPreview('service-status', snap);
    emitPreview('state-changed');
    return snap;
  },
  stop_service({ args }) {
    const id = args?.id as string;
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

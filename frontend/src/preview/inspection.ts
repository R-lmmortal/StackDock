import type { ServiceTelemetryPoint, ServiceMonitorData, PortEntry } from '../api';
import { previewState } from './state';
import type { PreviewHandlers } from './state';
import { nodeArchitecture } from './node';
import { billingArchitecture } from './billing';
import { gatewayArchitecture } from './gateway';
import { goArchitecture } from './go';
import { IS_MAC } from '../utils/platform';
export const inspection: PreviewHandlers = {
  inspect_service_architecture({ args, now }) {
    const sid = args?.serviceId as string;
    const svc = previewState.services.find((s) => s.id === sid);
    const isNode = svc?.kind === 'node';
    const isBilling = svc?.name === 'legacy-billing';
    const buildTool =
      svc?.kind === 'java_maven'
        ? 'Maven Multi-Module (Wrapper)'
        : svc?.kind === 'java_gradle'
          ? 'Gradle Multi-Project (Wrapper)'
          : isNode
            ? 'Node.js (pnpm)'
            : svc?.kind === 'python'
              ? 'Python (uv)'
              : svc?.kind === 'go'
                ? 'Go Modules'
                : 'Executable JAR';

    const fixture = { sid, svc, now, buildTool };
    if (isNode) return nodeArchitecture(fixture);
    if (svc?.kind === 'go') return goArchitecture(fixture);
    if (isBilling) return billingArchitecture(fixture);
    return gatewayArchitecture(fixture);
  },
  get_service_monitor({ args }) {
    const sid = args?.serviceId as string;
    const svc = previewState.services.find((s) => s.id === sid);
    const snap = previewState.snapshots.get(sid) ?? {
      service_id: sid,
      status: 'stopped',
      pid: null,
      exit_code: null,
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
    const running = snap.status === 'running' || snap.status === 'starting';
    const baseMem = snap.memory_mb ?? 246.5;
    const baseCpu = snap.cpu_percent ?? 3.4;
    const history: ServiceTelemetryPoint[] = running
      ? Array.from({ length: 18 }, (_, i) => {
          const isLast = i === 17;
          return {
            ts: new Date(Date.now() - (17 - i) * 3000).toISOString(),
            memory_mb: isLast
              ? baseMem
              : Math.round((baseMem - 14 + Math.sin(i * 0.45) * 11 + i * 0.75) * 10) / 10,
            cpu_percent: isLast
              ? baseCpu
              : Math.round((2.2 + Math.abs(Math.sin(i * 0.55)) * 4.8) * 10) / 10,
            process_count: snap.process_count || 2,
          };
        })
      : [];
    const logs = previewState.serviceLogs.get(sid) ?? [];
    const procName =
      svc?.kind === 'node'
        ? IS_MAC
          ? 'node'
          : 'node.exe'
        : svc?.kind === 'python'
          ? IS_MAC
            ? 'python3'
            : 'python.exe'
          : svc?.kind === 'go'
            ? IS_MAC
              ? svc.name
              : `${svc.name}.exe`
            : IS_MAC
              ? 'java'
              : 'java.exe';
    const activePort = svc?.expected_port ?? snap.detected_ports[0];
    const livePorts: PortEntry[] =
      running && activePort
        ? [
            {
              port: activePort,
              protocol: 'TCP',
              local_addr: `0.0.0.0:${activePort}`,
              pid: snap.pid ?? 12480,
              process_name: procName,
              executable_path:
                svc?.kind === 'node'
                  ? IS_MAC
                    ? '/Users/dev/.nvm/versions/node/v22.11.0/bin/node'
                    : 'C:\\Program Files\\nodejs\\node.exe'
                  : svc?.kind === 'python'
                    ? IS_MAC
                      ? '/Library/Frameworks/Python.framework/Versions/3.12/bin/python3'
                      : 'C:\\Users\\dev\\AppData\\Local\\Programs\\Python\\Python312\\python.exe'
                    : svc?.kind === 'go'
                      ? IS_MAC
                        ? `/var/folders/go-build/exe/${svc.name}`
                        : `C:\\Users\\dev\\AppData\\Local\\Temp\\go-build\\${svc.name}.exe`
                      : IS_MAC
                        ? '/Library/Java/JavaVirtualMachines/temurin-21.jdk/Contents/Home/bin/java'
                        : 'C:\\Users\\dev\\.jdks\\temurin-21.0.5\\bin\\java.exe',
              managed_service_id: sid,
              managed_service_name: svc?.name ?? sid,
              expected_by_services: svc ? [svc.name] : [],
              is_self: false,
            },
          ]
        : [];
    return {
      service_id: sid,
      snapshot: snap,
      history,
      health_history: [],
      processes: running
        ? [
            {
              pid: snap.pid ?? 12480,
              name: procName,
              memory_mb: Math.max(10, baseMem - 6.2),
              is_root: false,
            },
            {
              pid: (snap.pid ?? 12480) - 4,
              name: IS_MAC ? 'zsh' : 'cmd.exe',
              memory_mb: 6.2,
              is_root: true,
            },
          ]
        : [],
      ports: livePorts,
      log_stats: {
        total: logs.length,
        error_count: logs.filter((l) => l.level === 'error').length,
        warn_count: logs.filter((l) => l.level === 'warn').length,
        info_count: logs.filter((l) => l.level !== 'error' && l.level !== 'warn').length,
      },
      peak_memory_mb: running ? Math.round((baseMem + 9.2) * 10) / 10 : null,
      avg_memory_mb: running ? Math.round((baseMem - 4.8) * 10) / 10 : null,
      peak_cpu_percent: running ? 7.0 : null,
      tcp_latency_ms: running ? 1.1 : null,
    } satisfies ServiceMonitorData;
  },
};

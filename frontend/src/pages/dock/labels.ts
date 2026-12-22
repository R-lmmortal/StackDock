import { type Project, type Service, type ServiceKind, type Toolchain } from '../../api';
import { t } from '../../i18n';
import type { LaunchPhase } from '../../utils/launch';

export function formatUptime(startedAt: string | null, nowMs: number): string {
  if (!startedAt) return '';
  const start = Date.parse(startedAt);
  if (Number.isNaN(start)) return '';
  const sec = Math.max(0, Math.floor((nowMs - start) / 1000));
  const h = Math.floor(sec / 3600);
  const m = Math.floor((sec % 3600) / 60);
  const s = sec % 60;
  if (h > 0) {
    return `${String(h).padStart(2, '0')}:${String(m).padStart(2, '0')}:${String(s).padStart(2, '0')}`;
  }
  return `${String(m).padStart(2, '0')}:${String(s).padStart(2, '0')}`;
}

export function formatMemoryMb(mb: number | null | undefined): string {
  if (mb === null || mb === undefined || mb <= 0) return '';
  return mb >= 100 ? `${Math.round(mb)} MB` : `${mb.toFixed(1)} MB`;
}

export function buildDefaultLogFileName(serviceName: string): string {
  const safe = serviceName.replace(/[^A-Za-z0-9._-]+/g, '-').replace(/^-+|-+$/g, '') || 'service';
  const now = new Date();
  const stamp = [
    now.getFullYear(),
    String(now.getMonth() + 1).padStart(2, '0'),
    String(now.getDate()).padStart(2, '0'),
    '-',
    String(now.getHours()).padStart(2, '0'),
    String(now.getMinutes()).padStart(2, '0'),
    String(now.getSeconds()).padStart(2, '0'),
  ].join('');
  return `${safe}-${stamp}.log`;
}

export function shortKindLabel(kind: ServiceKind): string {
  switch (kind) {
    case 'node':
      return 'Node';
    case 'java_maven':
      return 'Maven';
    case 'java_gradle':
      return 'Gradle';
    case 'java_jar':
      return 'JAR';
    case 'python':
      return 'Python';
    case 'go':
      return 'Go';
    default:
      return 'Custom';
  }
}

/** Services with a build step: known build tools, or any command set to run before start. */
export function canBuild(service: Service): boolean {
  return (
    ['java_maven', 'java_gradle', 'node', 'python', 'go'].includes(service.kind) ||
    Boolean(service.pre_command)
  );
}

export function phaseLabel(phase: LaunchPhase): string {
  switch (phase.kind) {
    case 'waiting':
      return phase.other === null
        ? t('phase.waiting', { port: phase.port })
        : t('phase.otherPort', { port: phase.port, other: phase.other });
    case 'ready':
      return t('phase.ready', { seconds: phase.seconds });
    default:
      return t(`phase.${phase.kind}`);
  }
}

export function statusLabel(status: string): string {
  switch (status) {
    case 'running':
      return t('status.running');
    case 'starting':
      return t('status.starting');
    case 'stopping':
      return t('status.stopping');
    case 'crashed':
      return t('status.crashed');
    default:
      return t('status.stopped');
  }
}

export function shortJdkBadge(tc: Toolchain): string {
  const m = tc.name.match(/JDK\s*\d+/i);
  if (m) return m[0].toUpperCase();
  if (tc.version) {
    if (tc.version.startsWith('1.8')) return 'JDK 8';
    const maj = tc.version.split('.')[0];
    if (maj && /^\d+$/.test(maj)) return `JDK ${maj}`;
  }
  return tc.name.slice(0, 10);
}

export function resolveJdkForDisplay(
  service: Service,
  project: Project | undefined,
  jdks: Toolchain[],
): { tc: Toolchain | null; source: 'service' | 'project' | 'global' | 'system' } {
  if (service.jdk_id) {
    const tc = jdks.find((j) => j.id === service.jdk_id);
    if (tc) return { tc, source: 'service' };
  }
  if (project?.default_jdk_id) {
    const tc = jdks.find((j) => j.id === project.default_jdk_id);
    if (tc) return { tc, source: 'project' };
  }
  const def = jdks.find((j) => j.is_default);
  if (def) return { tc: def, source: 'global' };
  return { tc: null, source: 'system' };
}

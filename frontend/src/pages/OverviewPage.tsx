import React from 'react';
import {
  AlertTriangle,
  Check,
  FolderPlus,
  HeartPulse,
  Layers,
  Radar,
  Radio,
  ScrollText,
} from 'lucide-react';
import type { Overview, PortEntry, Project, Service, ServiceRuntimeSnapshot } from '../api';
import { api } from '../api';
import { EmptyState } from '../components/EmptyState';
import { HealthLabel } from '../components/HealthLabel';
import { Button, ServiceIconBadge, StatusDot } from '../components/UiPrimitives';
import { formatLocaleClock, useI18n } from '../i18n';
import { isUp, launchPhase } from '../utils/launch';
import { unexpectedConflicts } from '../utils/ports';
import { formatMemoryMb, phaseLabel } from './dock/labels';

function logTone(level: string): 'ok' | 'warn' | 'danger' | 'muted' {
  if (level === 'error') return 'danger';
  if (level === 'warn') return 'warn';
  if (level === 'info') return 'ok';
  return 'muted';
}

/** Scans once, and again after a service starts or stops. */
function usePortConflicts(
  projects: Project[],
  services: Service[],
  snapshots: Record<string, ServiceRuntimeSnapshot>,
): PortEntry[] {
  const [conflicts, setConflicts] = React.useState<PortEntry[]>([]);
  const state = services
    .map((s) => `${s.id}:${s.expected_port}:${snapshots[s.id]?.pid ?? ''}`)
    .join();
  const input = React.useRef({ projects, services });
  input.current = { projects, services };

  React.useEffect(() => {
    let live = true;
    const timer = window.setTimeout(async () => {
      try {
        const { projects, services } = input.current;
        const [entries, flows] = await Promise.all([
          api.scanListeningPorts(),
          Promise.all(projects.map((project) => api.getWorkflow(project.id))),
        ]);
        const external = new Set(flows.flatMap((flow) => flow.external));
        if (live) setConflicts(unexpectedConflicts(entries, services, external));
      } catch (err) {
        // The Ports page reports scan errors; here they only mean nothing to show.
        console.warn(err);
      }
    }, 300);
    return () => {
      live = false;
      window.clearTimeout(timer);
    };
  }, [state]);
  return conflicts;
}

const rowClass =
  'flex w-full items-center gap-3 px-4 py-2.5 text-left -outline-offset-2 transition-colors [@media(hover:hover)]:hover:bg-[var(--ds-hover)] cursor-pointer';
const cardClass =
  'shadow-[var(--ds-card-shadow)] divide-y divide-[var(--ds-hairline)] overflow-hidden rounded-xl border border-[var(--ds-hairline)] bg-[var(--ds-card-bg)]';

/** Answers "is anything wrong right now?". Starting and stopping stays on the dock page. */
export function OverviewPage({
  overview,
  projects,
  services,
  snapshots,
  onOpenImport,
  onDetectToolchains,
  onClearActivity,
  onOpenPorts,
  onSelectService,
  onShowFailure,
}: {
  overview: Overview | null;
  projects: Project[];
  services: Service[];
  snapshots: Record<string, ServiceRuntimeSnapshot>;
  onOpenImport: () => void;
  onDetectToolchains: () => void;
  onClearActivity: () => void;
  onOpenPorts: () => void;
  onSelectService: (serviceId: string) => void;
  onShowFailure: (serviceId: string) => void;
}) {
  const { t } = useI18n();
  const logs = overview?.recent_logs ?? [];
  const conflicts = usePortConflicts(projects, services, snapshots);
  const projectName = (service: Service) =>
    projects.find((project) => project.id === service.project_id)?.name ?? '';

  const crashed = services.filter((s) => snapshots[s.id]?.status === 'crashed');
  const live = services.filter((s) => isUp(snapshots[s.id]));
  // A single failed check is shown too, but only repeated ones make a service abnormal.
  const failing = live
    .filter((s) => snapshots[s.id].health?.failures)
    .sort(
      (a, b) =>
        Number(snapshots[b.id].health?.unhealthy) - Number(snapshots[a.id].health?.unhealthy),
    );
  const problems = crashed.length + failing.length + conflicts.length;

  const memoryOf = (service: Service) => snapshots[service.id].memory_mb ?? 0;
  const ranking = [...live].sort((a, b) => memoryOf(b) - memoryOf(a));
  const totalMemory = live.reduce((sum, service) => sum + memoryOf(service), 0);
  const peak = Math.max(1, ...live.map(memoryOf));

  if (!services.length) {
    return (
      <div className="flex h-full items-center justify-center overflow-y-auto">
        <EmptyState icon={Layers} title={t('overview.emptyTitle')} hint={t('overview.emptyDesc')}>
          <Button size="sm" variant="accent" onClick={onOpenImport}>
            <FolderPlus className="h-3.5 w-3.5" />
            {t('overview.scanImportBtn')}
          </Button>
          <Button size="sm" variant="secondary" onClick={onDetectToolchains}>
            <Radar className="h-3.5 w-3.5" />
            {t('overview.detectJdkBtn')}
          </Button>
        </EmptyState>
      </div>
    );
  }

  return (
    <div className="grid h-full grid-cols-1 content-start overflow-y-auto lg:content-stretch lg:grid-cols-[minmax(0,1fr)_320px] lg:overflow-hidden">
      <div className="space-y-7 lg:min-h-0 px-5 py-5 lg:overflow-y-auto">
        <header className="flex items-center gap-3.5">
          <span
            className={`flex h-10 w-10 shrink-0 items-center justify-center rounded-lg ${
              problems
                ? 'bg-[var(--ds-danger-soft)] text-[var(--ds-danger-text)]'
                : 'bg-[var(--ds-ok-soft)] text-[var(--ds-ok-text)]'
            }`}
          >
            {problems ? <AlertTriangle className="h-5 w-5" /> : <Check className="h-5 w-5" />}
          </span>
          <div className="min-w-0">
            <h2 className="text-lg font-semibold tracking-[-0.015em] text-[var(--ds-fg)]">
              {problems ? t('overview.problems', { count: problems }) : t('overview.noProblems')}
            </h2>
            <p className="mt-0.5 text-xs tabular-nums text-[var(--ds-fg-3)]">
              {t('overview.runningOf', { running: live.length, total: services.length })}
              {totalMemory > 0 && ` · ${formatMemoryMb(totalMemory)}`}
            </p>
          </div>
        </header>

        {problems > 0 && (
          <section className="space-y-3">
            <h2 className="text-sm font-semibold text-[var(--ds-fg)]">
              {t('overview.needsAttention')}
            </h2>
            <div className={cardClass}>
              {crashed.map((service) => {
                const snap = snapshots[service.id];
                const phase = launchPhase(service, snap, undefined, Date.now());
                return (
                  <button
                    key={service.id}
                    type="button"
                    onClick={() => onShowFailure(service.id)}
                    className={rowClass}
                  >
                    <ServiceIconBadge kind={service.kind} status="crashed" size="sm" />
                    <span className="min-w-0 flex-1">
                      <span className="block truncate text-sm font-medium text-[var(--ds-fg)]">
                        {service.name}
                      </span>
                      <span className="block truncate text-2xs text-[var(--ds-fg-3)]">
                        {projectName(service)}
                      </span>
                    </span>
                    <span className="shrink-0 text-xs text-[var(--ds-danger-text)]">
                      {phase && phaseLabel(phase)}
                      {snap.exit_code != null && ` · exit ${snap.exit_code}`}
                    </span>
                    <span className="flex shrink-0 items-center gap-1 text-xs font-medium text-[var(--ds-accent-text)]">
                      <ScrollText className="h-3.5 w-3.5" />
                      {t('failure.viewLog')}
                    </span>
                  </button>
                );
              })}
              {failing.map((service) => (
                <button
                  key={service.id}
                  type="button"
                  onClick={() => onSelectService(service.id)}
                  className={rowClass}
                >
                  <span className="flex h-7 w-7 shrink-0 items-center justify-center rounded-md bg-[var(--ds-warn-soft)] text-[var(--ds-warn-text)]">
                    <HeartPulse className="h-3.5 w-3.5" />
                  </span>
                  <span className="min-w-0 flex-1">
                    <span className="block truncate text-sm font-medium text-[var(--ds-fg)]">
                      {service.name}
                    </span>
                    <span className="block truncate text-2xs text-[var(--ds-fg-3)]">
                      {projectName(service)}
                    </span>
                  </span>
                  <span className="min-w-0 max-w-[60%] text-xs">
                    <HealthLabel sample={snapshots[service.id].health!} />
                  </span>
                </button>
              ))}
              {conflicts.map((entry) => (
                <button
                  key={`${entry.port}-${entry.pid}-${entry.local_addr}`}
                  type="button"
                  onClick={onOpenPorts}
                  className={rowClass}
                >
                  <span className="flex h-7 w-7 shrink-0 items-center justify-center rounded-md bg-[var(--ds-warn-soft)] text-[var(--ds-warn-text)]">
                    <Radio className="h-3.5 w-3.5" />
                  </span>
                  <span className="min-w-0 flex-1">
                    <span className="block truncate text-sm font-medium text-[var(--ds-fg)]">
                      {t('overview.portTaken', { port: entry.port })}
                    </span>
                    <span className="block truncate text-2xs text-[var(--ds-fg-3)]">
                      {t('overview.portTakenBy', {
                        name: entry.process_name,
                        pid: entry.pid,
                        services: entry.expected_by_services.join(', '),
                      })}
                    </span>
                  </span>
                  <span className="shrink-0 text-xs font-medium text-[var(--ds-accent-text)]">
                    {t('overview.openPorts')}
                  </span>
                </button>
              ))}
            </div>
          </section>
        )}

        <section className="space-y-3">
          <h2 className="text-sm font-semibold text-[var(--ds-fg)]">{t('overview.ranking')}</h2>
          {ranking.length === 0 ? (
            <p className="text-xs text-[var(--ds-fg-3)]">{t('overview.noneRunning')}</p>
          ) : (
            <div className={cardClass}>
              {ranking.map((service) => {
                const snap = snapshots[service.id];
                return (
                  <button
                    key={service.id}
                    type="button"
                    onClick={() => onSelectService(service.id)}
                    className={rowClass}
                  >
                    <span className="w-[34%] min-w-0">
                      <span className="block truncate text-sm font-medium text-[var(--ds-fg)]">
                        {service.name}
                      </span>
                      <span className="block truncate text-2xs text-[var(--ds-fg-3)]">
                        {projectName(service)}
                      </span>
                    </span>
                    <span className="h-1.5 min-w-0 flex-1 overflow-hidden rounded-full bg-[var(--ds-hairline)]">
                      <span
                        style={{ width: `${(memoryOf(service) / peak) * 100}%` }}
                        className="block h-full rounded-full bg-[var(--ds-accent)] transition-[width] duration-300 ease-out"
                      />
                    </span>
                    <span className="w-[68px] shrink-0 text-right font-mono-code text-xs tabular-nums text-[var(--ds-fg)]">
                      {formatMemoryMb(snap.memory_mb) || '—'}
                    </span>
                    <span
                      title="CPU"
                      className="w-[72px] shrink-0 text-right font-mono-code text-2xs tabular-nums text-[var(--ds-fg-3)]"
                    >
                      CPU {snap.cpu_percent == null ? '—' : `${snap.cpu_percent.toFixed(1)}%`}
                    </span>
                  </button>
                );
              })}
            </div>
          )}
        </section>
      </div>

      <aside className="flex flex-col lg:min-h-0 border-t border-[var(--ds-hairline)] bg-[var(--ds-rail)] lg:border-t-0 lg:border-l">
        <div className="flex h-14 shrink-0 items-center justify-between px-5">
          <h2 className="text-sm font-semibold text-[var(--ds-fg)]">
            {t('overview.activityTitle')}
          </h2>
          {logs.length > 0 && (
            <Button size="xs" variant="ghost" onClick={onClearActivity}>
              {t('common.clear')}
            </Button>
          )}
        </div>
        <div className="flex-1 px-5 pb-5 lg:overflow-y-auto">
          {logs.length === 0 ? (
            <p className="text-xs text-[var(--ds-fg-3)]">{t('overview.activityEmpty')}</p>
          ) : (
            <ol className="space-y-3">
              {logs.map((log) => (
                <li key={log.id} className="flex gap-2.5 text-xs leading-snug">
                  <span className="flex h-[1.375em] shrink-0 items-center">
                    <StatusDot tone={logTone(log.level)} size="sm" />
                  </span>
                  <span className="min-w-0 flex-1 break-words text-[var(--ds-fg-2)]">
                    {log.message}
                  </span>
                  <span className="shrink-0 font-mono-code text-2xs leading-[1.6] tabular-nums text-[var(--ds-fg-3)]">
                    {formatLocaleClock(log.created_at)}
                  </span>
                </li>
              ))}
            </ol>
          )}
        </div>
      </aside>
    </div>
  );
}

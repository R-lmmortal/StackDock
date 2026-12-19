import {
  Activity,
  AlertCircle,
  ArrowRight,
  Check,
  ChevronRight,
  Cpu,
  FolderPlus,
  Layers,
  ListOrdered,
  Play,
  Radar,
  Radio,
  Square,
} from 'lucide-react';
import type {
  Overview,
  Project,
  Service,
  ServiceRuntimeSnapshot,
  ServiceTelemetryPoint,
  Toolchain,
} from '../api';
import { api } from '../api';
import { HealthLabel } from '../components/HealthLabel';
import { ResourceTrendCard } from '../components/ResourceTrendCard';
import { Button, ServiceIconBadge, StatusDot, Tag } from '../components/UiPrimitives';
import { formatLocaleClock, useI18n } from '../i18n';

function logTone(level: string): 'ok' | 'warn' | 'danger' | 'muted' {
  if (level === 'error') return 'danger';
  if (level === 'warn') return 'warn';
  if (level === 'info') return 'ok';
  return 'muted';
}

export function OverviewPage({
  overview,
  projects,
  services,
  toolchains,
  snapshots,
  telemetryByService,
  onOpenImport,
  onDetectToolchains,
  onClearActivity,
  onNavigate,
  onSelectServiceAndGoDock,
  onToast,
}: {
  overview: Overview | null;
  projects: Project[];
  services: Service[];
  toolchains: Toolchain[];
  snapshots: Record<string, ServiceRuntimeSnapshot>;
  telemetryByService: Record<string, ServiceTelemetryPoint[]>;
  onOpenImport: () => void;
  onDetectToolchains: () => void;
  onClearActivity: () => void;
  onNavigate: (tab: 'dock' | 'overview' | 'ports' | 'toolchains' | 'settings') => void;
  onSelectServiceAndGoDock: (serviceId: string | null) => void;
  onToast: (msg: string, tone?: 'ok' | 'error') => void;
}) {
  const { locale, t } = useI18n();
  const totalProjects = overview?.total_projects ?? projects.length;
  const totalServices = overview?.total_services ?? services.length;
  const runningServices = overview?.running_services ?? 0;
  const crashedServices = overview?.crashed_services ?? 0;
  const totalJdks = overview?.total_jdks ?? toolchains.filter((t) => t.kind === 'jdk').length;
  const totalToolchains = overview?.total_toolchains ?? toolchains.length;
  const logs = overview?.recent_logs ?? [];
  const runningRatio = totalServices > 0 ? Math.round((runningServices / totalServices) * 100) : 0;

  const liveMemoryMb = Object.values(snapshots).reduce((acc, s) => {
    if ((s.status === 'running' || s.status === 'starting') && s.memory_mb) {
      return acc + s.memory_mb;
    }
    return acc;
  }, 0);
  const totalMemoryMb = Math.round((liveMemoryMb || overview?.total_memory_mb || 0) * 10) / 10;

  const isLive = (serviceId: string) => {
    const st = snapshots[serviceId]?.status;
    return st === 'running' || st === 'starting';
  };
  const liveServices = projects.flatMap((p) =>
    services.filter((s) => s.project_id === p.id && isLive(s.id)),
  );
  const checked = liveServices.filter((s) => snapshots[s.id].health);
  const failing = checked.filter((s) => snapshots[s.id].health?.failures)
    .sort((a, b) => Number(snapshots[b.id].health?.unhealthy) - Number(snapshots[a.id].health?.unhealthy));
  const crashedNames = services
    .filter((s) => snapshots[s.id]?.status === 'crashed')
    .map((s) => s.name);
  const liveProjects = new Set(liveServices.map((s) => s.project_id)).size;
  const defaultJdk = toolchains.find((t) => t.kind === 'jdk' && t.is_default);

  async function handleStartProject(project: Project) {
    try {
      await api.startProject(project.id);
      onToast(
        project.wait_for_port_ready
          ? t('overview.startingOrdered', { name: project.name })
          : t('overview.startingProject', { name: project.name }),
      );
    } catch (err) {
      onToast(err instanceof Error ? err.message : t('common.startFailed'), 'error');
    }
  }

  async function handleStopProject(project: Project) {
    try {
      await api.stopProject(project.id);
      onToast(t('overview.stoppedProject', { name: project.name }));
    } catch (err) {
      onToast(err instanceof Error ? err.message : t('common.stopFailed'), 'error');
    }
  }

  return (
    <div className="flex h-full flex-col overflow-y-auto lg:overflow-hidden">
      {/* Unified Flush 4-Column KPI Strip (zero redundant box-shadow spam) */}
      <section className="grid shrink-0 grid-cols-2 stat-grid border-b border-[var(--ds-hairline)] bg-[var(--ds-surface)]/35 lg:grid-cols-4">
        <div className="px-5 py-4">
          <div className="flex items-center justify-between">
            <span className="text-xs font-medium text-[var(--ds-fg-2)]">
              {t('overview.kpiRunning')}
            </span>
            <Activity className="h-3.5 w-3.5 text-[var(--ds-ok-text)]" />
          </div>
          <div className="mt-2 flex items-baseline gap-1.5">
            <span className="tabular-nums text-xl font-semibold leading-none tracking-[-0.025em] text-[var(--ds-fg)]">
              {runningServices}
            </span>
            <span className="tabular-nums text-xs text-[var(--ds-fg-3)]">
              / {totalServices}
            </span>
          </div>
          <div className="mt-2.5 flex items-center justify-between gap-2 text-2xs text-[var(--ds-fg-3)]">
            <div className="h-1 flex-1 overflow-hidden rounded-full bg-[var(--ds-hairline)]">
              <div
                style={{ width: `${totalServices === 0 ? 0 : Math.max(runningServices > 0 ? 10 : 0, runningRatio)}%` }}
                className="h-full rounded-full bg-[var(--ds-ok)] transition-[width] duration-300 ease-out"
              />
            </div>
            <span className="shrink-0 tabular-nums font-mono-code">
              {totalMemoryMb > 0
                ? t('overview.memLabel', {
                    value: totalMemoryMb >= 100 ? Math.round(totalMemoryMb) : totalMemoryMb.toFixed(1),
                  })
                : `${runningRatio}%`}
            </span>
          </div>
        </div>

        <div className="px-5 py-4">
          <div className="flex items-center justify-between">
            <span className="text-xs font-medium text-[var(--ds-fg-2)]">
              {t('overview.kpiHealth')}
            </span>
            {crashedServices > 0 ? (
              <AlertCircle className="h-3.5 w-3.5 text-[var(--ds-danger-text)]" />
            ) : (
              <Check className="h-3.5 w-3.5 text-[var(--ds-ok-text)]" />
            )}
          </div>
          <div className="mt-2 flex items-baseline gap-1.5">
            <span
              className={`tabular-nums text-xl font-semibold leading-none tracking-[-0.025em] ${
                crashedServices > 0 ? 'text-[var(--ds-danger-text)]' : 'text-[var(--ds-fg)]'
              }`}
            >
              {crashedServices}
            </span>
            <span className="text-xs text-[var(--ds-fg-3)]">{t('overview.crashedUnit')}</span>
          </div>
          <div className="mt-2.5 truncate text-2xs text-[var(--ds-fg-3)]">
            {crashedServices > 0
              ? crashedNames.join(locale === 'en' ? ', ' : '、') || t('overview.checkDockLogs')
              : runningServices > 0
                ? t('overview.allHealthy')
                : t('overview.noneRunning')}
          </div>
        </div>

        <div className="px-5 py-4">
          <div className="flex items-center justify-between">
            <span className="text-xs font-medium text-[var(--ds-fg-2)]">
              {t('overview.kpiProjects')}
            </span>
            <Layers className="h-3.5 w-3.5 text-[var(--ds-accent-text)]" />
          </div>
          <div className="mt-2 flex items-baseline gap-1.5">
            <span className="tabular-nums text-xl font-semibold leading-none tracking-[-0.025em] text-[var(--ds-fg)]">
              {totalProjects}
            </span>
            <span className="tabular-nums text-xs text-[var(--ds-fg-3)]">
              {t('overview.projectsUnit')}
            </span>
          </div>
          <div className="mt-2.5 truncate text-2xs text-[var(--ds-fg-3)]">
            {liveProjects > 0
              ? t('overview.liveProjects', { count: liveProjects })
              : t('overview.noneActive')}
          </div>
        </div>

        <div className="px-5 py-4">
          <div className="flex items-center justify-between">
            <span className="text-xs font-medium text-[var(--ds-fg-2)]">
              {t('overview.kpiJdks')}
            </span>
            <Cpu className="h-3.5 w-3.5 text-[var(--ds-warn-text)]" />
          </div>
          <div className="mt-2 flex items-baseline gap-1.5">
            <span className="tabular-nums text-xl font-semibold leading-none tracking-[-0.025em] text-[var(--ds-fg)]">
              {totalJdks}
            </span>
            <span className="tabular-nums text-xs text-[var(--ds-fg-3)]">
              {t('overview.availableUnit')}
            </span>
          </div>
          <div className="mt-2.5 truncate text-2xs text-[var(--ds-fg-3)]">
            {defaultJdk
              ? t('overview.globalDefault', { name: defaultJdk.name })
              : t('overview.noGlobalDefault', { count: totalToolchains })}
          </div>
        </div>
      </section>

      {/* Main 2-column workspace: Project Stacks + Activity Feed */}
      <div className="grid shrink-0 grid-cols-1 lg:min-h-0 lg:flex-1 lg:shrink lg:grid-cols-[minmax(0,1fr)_320px]">
        {/* Left: Project Group Cards */}
        <div className="flex min-h-0 flex-col border-b border-[var(--ds-hairline)] lg:border-r lg:border-b-0">
          <div className="flex shrink-0 items-center justify-between gap-2 px-5 pt-4 pb-3">
            <h2 className="text-sm font-semibold text-[var(--ds-fg)]">
              {t('overview.workbenchTitle')}
            </h2>
            <div className="flex items-center gap-1.5">
              <Button size="xs" variant="ghost" onClick={() => onNavigate('ports')}>
                <Radio className="h-3.5 w-3.5" />
                {t('nav.ports')}
              </Button>
              <Button size="xs" variant="ghost" onClick={() => onNavigate('toolchains')}>
                <Radar className="h-3.5 w-3.5" />
                {t('nav.toolchains')}
              </Button>
            </div>
          </div>

          <div className="flex-1 px-5 pb-5 lg:overflow-y-auto">
            {checked.length > 0 && (
              <section className="mb-4 space-y-2 rounded-lg border border-[var(--ds-hairline)] px-4 py-3 text-xs">
                <div className="flex items-center justify-between gap-2">
                  <strong>{t('history.summary')}</strong>
                  <span className={failing.length ? 'text-[var(--ds-warn-text)]' : 'text-[var(--ds-ok-text)]'}>
                    {t('history.coverage', { passed: checked.length - failing.length, total: checked.length })}
                  </span>
                </div>
                {failing.map((svc) => (
                  <button key={svc.id} type="button" onClick={() => onSelectServiceAndGoDock(svc.id)}
                    className="flex w-full cursor-pointer flex-wrap items-center justify-between gap-1 rounded-md py-1 text-left hover:bg-[var(--ds-hover)]">
                    <span className="truncate font-medium">
                      {projects.find((project) => project.id === svc.project_id)?.name} / {svc.name}
                    </span>
                    <HealthLabel sample={snapshots[svc.id].health!} />
                  </button>
                ))}
              </section>
            )}
            {projects.length === 0 ? (
              <div className="rounded-xl bg-[var(--ds-surface)]/45 p-6 ring-1 ring-inset ring-[var(--ds-hairline)]">
                <h3 className="text-base font-semibold text-[var(--ds-fg)]">
                  {t('overview.emptyTitle')}
                </h3>
                <p className="mt-1.5 max-w-[440px] text-sm leading-relaxed text-[var(--ds-fg-2)]">
                  {t('overview.emptyDesc')}
                </p>
                <div className="mt-4 flex flex-wrap gap-2">
                  <Button size="sm" variant="accent" onClick={onOpenImport}>
                    <FolderPlus className="h-3.5 w-3.5" />
                    {t('overview.scanImportBtn')}
                    <ArrowRight className="h-3.5 w-3.5" />
                  </Button>
                  <Button size="sm" variant="secondary" onClick={onDetectToolchains}>
                    <Radar className="h-3.5 w-3.5" />
                    {t('overview.detectJdkBtn')}
                  </Button>
                </div>
              </div>
            ) : (
              <div
                className={`grid grid-cols-1 gap-4 ${projects.length >= 2 ? 'xl:grid-cols-2' : ''}`}
              >
                {projects.map((proj) => {
                  const projSvcs = services.filter((s) => s.project_id === proj.id);
                  const running = projSvcs.filter((s) => {
                    const st = snapshots[s.id]?.status;
                    return st === 'running' || st === 'starting';
                  }).length;
                  const projMemMb =
                    Math.round(
                      projSvcs.reduce((acc, s) => {
                        const snap = snapshots[s.id];
                        if (
                          snap &&
                          (snap.status === 'running' || snap.status === 'starting') &&
                          snap.memory_mb
                        ) {
                          return acc + snap.memory_mb;
                        }
                        return acc;
                      }, 0) * 10,
                    ) / 10;
                  const projJdk = proj.default_jdk_id
                    ? toolchains.find((t) => t.id === proj.default_jdk_id)
                    : null;

                  return (
                    <div
                      key={proj.id}
                      className="shadow-[var(--ds-card-shadow)] flex flex-col justify-between overflow-hidden rounded-xl border border-[var(--ds-hairline)] bg-[var(--ds-card-bg)]"
                    >
                      {/* Clean Project Header */}
                      <div className="flex items-start justify-between gap-3 border-b border-[var(--ds-hairline)] px-4 py-3">
                        <div className="min-w-0">
                          <div className="flex flex-wrap items-center gap-2">
                            <h3 className="truncate text-sm font-semibold text-[var(--ds-fg)]">
                              {proj.name}
                            </h3>
                            {projJdk && <Tag tone="warn">{projJdk.name}</Tag>}
                            {proj.wait_for_port_ready && (
                              <span
                                title={t('overview.orderedTitle')}
                                className="text-[var(--ds-fg-3)]"
                              >
                                <ListOrdered className="h-3.5 w-3.5" />
                              </span>
                            )}
                          </div>
                          {proj.root_dir && (
                            <p className="mt-0.5 truncate font-mono-code text-2xs text-[var(--ds-fg-3)]">
                              {proj.root_dir}
                            </p>
                          )}
                        </div>
                        <div className="flex shrink-0 items-center gap-1.5">
                          {projMemMb > 0 && (
                            <Tag tone="neutral">
                              {projMemMb >= 100 ? Math.round(projMemMb) : projMemMb.toFixed(1)} MB
                            </Tag>
                          )}
                          <Tag tone={running > 0 ? 'ok' : 'neutral'}>
                            {t('overview.runningFraction', { running, total: projSvcs.length })}
                          </Tag>
                        </div>
                      </div>

                      {/* Flush Service Rows (zero nested shadow chips) */}
                      <div className="divide-y divide-[var(--ds-hairline)]">
                        {projSvcs.map((svc) => {
                          const snap = snapshots[svc.id];
                          const st = snap?.status ?? 'stopped';
                          const svcRunning = st === 'running' || st === 'starting';
                          return (
                            <button
                              key={svc.id}
                              type="button"
                              onClick={() => onSelectServiceAndGoDock(svc.id)}
                              className="group flex w-full items-center justify-between gap-3 px-4 py-2.5 text-left -outline-offset-2 transition-colors [@media(hover:hover)]:hover:bg-[var(--ds-hover)] cursor-pointer"
                            >
                              <div className="flex min-w-0 items-center gap-2.5">
                                <ServiceIconBadge kind={svc.kind} status={st} size="sm" />
                                <div className="min-w-0">
                                  <div className="truncate text-sm font-medium text-[var(--ds-fg)]">
                                    {svc.name}
                                  </div>
                                  <div className="truncate font-mono-code text-2xs text-[var(--ds-fg-3)]">
                                    {svc.command}
                                  </div>
                                </div>
                              </div>
                              <div className="flex shrink-0 items-center gap-2.5 text-2xs tabular-nums">
                                {svc.expected_port && (
                                  <span
                                    className={`font-mono-code ${
                                      svcRunning
                                        ? 'font-medium text-[var(--ds-ok-text)]'
                                        : 'text-[var(--ds-fg-3)]'
                                    }`}
                                  >
                                    :{svc.expected_port}
                                  </span>
                                )}
                                {svcRunning && snap?.memory_mb ? (
                                  <span className="font-mono-code text-[var(--ds-fg-2)]">
                                    {snap.memory_mb >= 100
                                      ? `${Math.round(snap.memory_mb)} MB`
                                      : `${snap.memory_mb.toFixed(1)} MB`}
                                  </span>
                                ) : null}
                                <ChevronRight className="h-3.5 w-3.5 text-[var(--ds-fg-3)] opacity-50 transition-opacity [@media(hover:hover)]:group-hover:opacity-100" />
                              </div>
                            </button>
                          );
                        })}
                      </div>

                      {/* Clean Footer Actions */}
                      <div className="flex items-center justify-between border-t border-[var(--ds-hairline)] bg-[var(--ds-canvas)]/50 px-4 py-2.5">
                        <div className="flex items-center gap-1.5">
                          <Button
                            size="xs"
                            variant={running > 0 ? 'secondary' : 'success'}
                            disabled={projSvcs.length === 0}
                            onClick={() => handleStartProject(proj)}
                          >
                            <Play className="h-3 w-3 fill-current" />
                            {t('overview.startGroup')}
                          </Button>
                          {running > 0 && (
                            <Button
                              size="xs"
                              variant="stop"
                              onClick={() => handleStopProject(proj)}
                            >
                              <Square className="h-2.5 w-2.5 fill-current" />
                              {t('overview.stopGroup')}
                            </Button>
                          )}
                        </div>

                        <button
                          type="button"
                          onClick={() => onSelectServiceAndGoDock(projSvcs[0]?.id ?? null)}
                          className="inline-flex items-center gap-0.5 text-xs font-medium text-[var(--ds-accent-text)] [@media(hover:hover)]:hover:opacity-80 cursor-pointer"
                        >
                          {t('overview.openDock')}
                          <ChevronRight className="h-3.5 w-3.5" />
                        </button>
                      </div>
                    </div>
                  );
                })}
              </div>
            )}

            {liveServices.length > 0 && (
              <section className="mt-6">
                <div className="mb-3 flex items-baseline gap-2">
                  <h2 className="text-sm font-semibold text-[var(--ds-fg)]">
                    {t('overview.resourceTrends')}
                  </h2>
                  <span className="text-2xs text-[var(--ds-fg-3)]">{t('overview.last3Min')}</span>
                </div>
                <div className="grid grid-cols-1 gap-4 sm:grid-cols-2">
                  {liveServices.map((svc) => (
                    <ResourceTrendCard
                      key={`${svc.id}-${snapshots[svc.id].started_at ?? ''}`}
                      service={svc}
                      snapshot={snapshots[svc.id]}
                      live={telemetryByService[svc.id] ?? []}
                      onOpen={() => onSelectServiceAndGoDock(svc.id)}
                    />
                  ))}
                </div>
              </section>
            )}
          </div>
        </div>

        {/* Right: Calm Activity Timeline */}
        <aside className="flex min-h-0 flex-col bg-[var(--ds-rail)]">
          <div className="flex shrink-0 items-center justify-between px-5 pt-4 pb-3">
            <span className="text-sm font-semibold text-[var(--ds-fg)]">
              {t('overview.activityTitle')}
            </span>
            {logs.length > 0 && (
              <Button size="xs" variant="ghost" onClick={onClearActivity}>
                {t('common.clear')}
              </Button>
            )}
          </div>

          <div className="flex-1 px-4 pb-5 lg:overflow-y-auto">
            {logs.length === 0 ? (
              <p className="px-1 text-xs text-[var(--ds-fg-3)]">
                {t('overview.activityEmpty')}
              </p>
            ) : (
              <div className="divide-y divide-[var(--ds-hairline)] rounded-xl border border-[var(--ds-hairline)] bg-[var(--ds-canvas)]/75">
                {logs.map((log) => (
                  <div
                    key={log.id}
                    className="px-3.5 py-2.5 transition-colors [@media(hover:hover)]:hover:bg-[var(--ds-hover)]"
                  >
                    <div className="flex items-center justify-between gap-2 text-2xs text-[var(--ds-fg-3)]">
                      <span className="flex items-center gap-1.5 font-mono-code uppercase">
                        <StatusDot tone={logTone(log.level)} size="sm" />
                        {log.category}
                      </span>
                      <span className="tabular-nums font-mono-code">
                        {formatLocaleClock(log.created_at)}
                      </span>
                    </div>
                    <p className="mt-1 text-xs leading-snug text-[var(--ds-fg-2)]">
                      {log.message}
                    </p>
                  </div>
                ))}
              </div>
            )}
          </div>
        </aside>
      </div>
    </div>
  );
}

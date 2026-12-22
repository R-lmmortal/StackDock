import type { DockState } from './useDockState';
import {
  AlertTriangle,
  ExternalLink,
  Hammer,
  Play,
  RefreshCw,
  RotateCw,
  Square,
} from 'lucide-react';
import { openExternalUrl } from '../../api';
import { Button, ServiceIconBadge, Tag } from '../../components/UiPrimitives';
import { isPending } from '../../utils/launch';
import { canBuild, formatMemoryMb, formatUptime, phaseLabel, statusLabel } from './labels';
import { JdkQuickMenu } from './JdkQuickMenu';
import { BuildActionMenu } from './BuildActionMenu';
import { BranchLabel } from './BranchLabel';
import { serviceBranch } from '../../utils/branches';
import { ServiceMore } from './ServiceMore';
import { useI18n } from '../../i18n';

export function Header(props: DockState) {
  const { t } = useI18n();
  const {
    jdks,
    selectedService,
    selectedProject,
    selectedSnap,
    branches,
    isSelectedRunning,
    inheritedJdk,
    handleStart,
    handleStop,
    handleRestart,
    handleBuildAction,
    handleQuickSwitchJdk,
    activeUrls,
    phaseOf,
    nowMs,
  } = props;
  if (!selectedService) return null;
  const branch = serviceBranch(selectedService.id, selectedSnap, branches);
  const phase = phaseOf(selectedService);
  const memory = formatMemoryMb(selectedSnap?.memory_mb);
  // A service that never logs its address still has one once its expected port is open.
  const url =
    activeUrls[0] ??
    (isSelectedRunning && selectedSnap?.ready_at && selectedService.expected_port
      ? `http://localhost:${selectedService.expected_port}`
      : null);
  return (
    <>
      <header className="service-heading shrink-0 pt-4 pb-3">
        <div className="flex items-center justify-between gap-3">
          <div className="flex min-w-0 flex-1 items-center gap-3">
            <ServiceIconBadge
              kind={selectedService.kind}
              status={isPending(phase) ? 'starting' : (selectedSnap?.status ?? 'stopped')}
              size="md"
            />
            <div className="min-w-0 flex-1">
              <div className="flex items-center gap-2 overflow-hidden">
                <h2
                  title={selectedService.name}
                  className="line-clamp-2 break-all text-[calc(20px*var(--ds-ui-scale))] leading-7 font-semibold tracking-[-0.015em] text-[var(--ds-fg)]"
                >
                  {selectedService.name}
                </h2>
                <span className="shrink-0">
                  <Tag
                    tone={
                      isPending(phase)
                        ? 'warn'
                        : selectedSnap?.status === 'running'
                          ? 'ok'
                          : selectedSnap?.status === 'crashed'
                            ? 'danger'
                            : selectedSnap?.status === 'stopping'
                              ? 'warn'
                              : 'neutral'
                    }
                  >
                    {phase && phase.kind !== 'ready'
                      ? phaseLabel(phase)
                      : statusLabel(selectedSnap?.status ?? 'stopped')}
                  </Tag>
                </span>
              </div>

              {/* Crisp Single-Line Metadata */}
              <div className="mt-0.5 flex items-center gap-1.5 overflow-hidden text-xs text-[var(--ds-fg-3)]">
                {url && (
                  <button
                    title={url}
                    type="button"
                    onClick={() => openExternalUrl(url)}
                    className="flex min-w-0 shrink-0 items-center gap-1 font-mono-code text-xs font-medium text-[var(--ds-accent-text)] [@media(hover:hover)]:hover:underline cursor-pointer"
                  >
                    <span className="max-w-[220px] truncate">
                      {url.replace(/^https?:\/\//, '')}
                    </span>
                    <ExternalLink className="h-3 w-3 shrink-0" />
                  </button>
                )}
                {isSelectedRunning && selectedSnap?.started_at && (
                  <span
                    className={`${url ? 'service-meta' : ''} shrink-0 tabular-nums font-mono-code text-2xs text-[var(--ds-fg-2)]`}
                  >
                    {formatUptime(selectedSnap.started_at, nowMs)}
                  </span>
                )}
                {isSelectedRunning && memory && (
                  <span className="service-meta shrink-0 tabular-nums font-mono-code text-2xs text-[var(--ds-fg-2)]">
                    {memory}
                  </span>
                )}
                {selectedProject && (
                  <span
                    title={selectedProject.name}
                    className={`truncate ${isSelectedRunning ? 'service-meta service-project' : ''}`}
                  >
                    {selectedProject.name}
                  </span>
                )}
                {branch && (
                  <>
                    <span className="shrink-0">·</span>
                    <BranchLabel branch={branch} running={isSelectedRunning} />
                  </>
                )}
                {/* While running, the address and uptime need the room. */}
                {!isSelectedRunning &&
                  selectedService.module_name &&
                  selectedService.module_name !== selectedService.name && (
                    <>
                      <span className="shrink-0">·</span>
                      <span className="max-w-[110px] shrink-0 truncate font-mono-code text-2xs">
                        {selectedService.module_name}
                      </span>
                    </>
                  )}
                {!isSelectedRunning && selectedService.spring_profile && (
                  <>
                    <span className="shrink-0">·</span>
                    <span className="max-w-[45%] truncate font-mono-code text-2xs text-[var(--ds-fg-2)]">
                      profile:{selectedService.spring_profile}
                    </span>
                  </>
                )}
                {!isSelectedRunning &&
                  selectedSnap?.exit_code !== null &&
                  selectedSnap?.exit_code !== undefined && (
                    <>
                      <span className="shrink-0">·</span>
                      <span className="shrink-0 tabular-nums font-mono-code text-2xs">
                        exit {selectedSnap.exit_code}
                      </span>
                    </>
                  )}
              </div>
            </div>
          </div>

          {/* Fixed-Height Single-Row Right Action Cluster */}
          <div className="service-actions flex shrink-0 items-center gap-1.5">
            {selectedService.kind.startsWith('java_') && (
              <JdkQuickMenu
                jdks={jdks}
                selectedJdkId={selectedService.jdk_id}
                inheritedLabel={inheritedJdk}
                onSelect={(nextId) => handleQuickSwitchJdk(selectedService, nextId)}
              />
            )}

            {isSelectedRunning ? (
              <>
                <Button
                  size="sm"
                  variant="secondary"
                  onClick={() => handleRestart(selectedService)}
                >
                  <RotateCw className="h-3.5 w-3.5" />
                  {t('header.restart')}
                </Button>
                <Button size="sm" variant="stop" onClick={() => handleStop(selectedService)}>
                  <Square className="h-3 w-3 fill-current" />
                  {t('header.stop')}
                </Button>
              </>
            ) : (
              <Button size="sm" variant="success" onClick={() => handleStart(selectedService)}>
                <Play className="h-3.5 w-3.5 fill-current" />
                {t('header.start')}
              </Button>
            )}

            {canBuild(selectedService) && (
              <BuildActionMenu
                service={selectedService}
                isRunning={isSelectedRunning}
                onAction={(act) => handleBuildAction(selectedService, act)}
              />
            )}

            <ServiceMore key={selectedService.id} {...props} />
          </div>
        </div>

        {/* Live JAR / Dependency / Multi-module Source Staleness Alert */}
        {isSelectedRunning && selectedSnap?.stale_reason && (
          <div className="mt-3 flex flex-wrap items-center justify-between gap-2.5 rounded-lg bg-[var(--ds-warn-soft)] px-3.5 py-2 text-xs text-[var(--ds-warn-text)]">
            <div className="flex min-w-0 items-center gap-2 font-medium">
              <AlertTriangle className="h-3.5 w-3.5 shrink-0" />
              <span className="truncate">{selectedSnap.stale_reason}</span>
            </div>
            <div className="flex shrink-0 items-center gap-1.5">
              {selectedSnap.stale_kind === 'deps' ? (
                <Button
                  size="xs"
                  variant="accent"
                  onClick={() => handleBuildAction(selectedService, 'refresh_and_restart')}
                >
                  <RefreshCw className="h-3 w-3" />
                  {t('header.refreshAndRestart')}
                </Button>
              ) : selectedService.kind === 'java_jar' ? (
                <Button size="xs" variant="accent" onClick={() => handleRestart(selectedService)}>
                  <RotateCw className="h-3 w-3" />
                  {t('header.restartLoadJar')}
                </Button>
              ) : (
                <Button
                  size="xs"
                  variant="accent"
                  onClick={() => handleBuildAction(selectedService, 'build_and_restart')}
                >
                  <Hammer className="h-3 w-3" />
                  {t('header.buildAndRestart')}
                </Button>
              )}
            </div>
          </div>
        )}
      </header>
    </>
  );
}

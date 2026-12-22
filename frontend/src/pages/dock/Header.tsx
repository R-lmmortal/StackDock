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
import { formatUptime, statusLabel } from './labels';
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
    nowMs,
  } = props;
  if (!selectedService) return null;
  const branch = serviceBranch(selectedService.id, selectedSnap, branches);
  return (
    <>
      <header className="service-heading shrink-0 pt-4 pb-3">
        <div className="flex items-center justify-between gap-3">
          <div className="flex min-w-0 flex-1 items-center gap-3">
            <ServiceIconBadge
              kind={selectedService.kind}
              status={selectedSnap?.status ?? 'stopped'}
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
                      selectedSnap?.status === 'running'
                        ? 'ok'
                        : selectedSnap?.status === 'crashed'
                          ? 'danger'
                          : selectedSnap?.status === 'starting' ||
                              selectedSnap?.status === 'stopping'
                            ? 'warn'
                            : 'neutral'
                    }
                  >
                    {statusLabel(selectedSnap?.status ?? 'stopped', selectedSnap?.is_prebuilding)}
                  </Tag>
                </span>
                {activeUrls.slice(0, 1).map((url) => (
                  <button
                    key={url}
                    title={url}
                    type="button"
                    onClick={() => openExternalUrl(url)}
                    className="service-url shrink-0 items-center gap-1 rounded-sm bg-[var(--ds-accent-soft)] px-2 py-[2px] font-mono-code text-2xs font-medium text-[var(--ds-accent-text)] [@media(hover:hover)]:hover:opacity-85 active:scale-95 transition-[transform,opacity] duration-150 cursor-pointer"
                  >
                    <span>{url.replace(/^https?:\/\//, '')}</span>
                    <ExternalLink className="h-2.5 w-2.5" />
                  </button>
                ))}
              </div>

              {/* Crisp Single-Line Metadata */}
              <div className="mt-0.5 flex items-center gap-1.5 overflow-hidden text-xs text-[var(--ds-fg-3)]">
                {selectedProject && (
                  <span title={selectedProject.name} className="truncate">
                    {selectedProject.name}
                  </span>
                )}
                {branch && (
                  <>
                    <span className="shrink-0">·</span>
                    <BranchLabel branch={branch} running={isSelectedRunning} />
                  </>
                )}
                {/* While running, the uptime takes this slot so the project name stays readable. */}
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
                {isSelectedRunning && selectedSnap?.started_at && (
                  <>
                    <span className="shrink-0">·</span>
                    <span className="shrink-0 tabular-nums font-mono-code text-2xs text-[var(--ds-fg-2)]">
                      {formatUptime(selectedSnap.started_at, nowMs)}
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

            {(selectedService.kind === 'java_maven' ||
              selectedService.kind === 'java_gradle' ||
              selectedService.kind === 'node' ||
              selectedService.kind === 'python' ||
              selectedService.kind === 'go' ||
              Boolean(selectedService.pre_command)) && (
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

import type { DockState } from './useDockState';
import type { Service, Project } from '../../api';
import { LoaderCircle, Play, Square } from 'lucide-react';
import { ServiceIconBadge } from '../../components/UiPrimitives';
import {
  formatMemoryMb,
  phaseLabel,
  statusLabel,
  shortKindLabel,
  shortJdkBadge,
  resolveJdkForDisplay,
} from './labels';
import { BranchLabel } from './BranchLabel';
import { serviceBranch } from '../../utils/branches';
import { isPending } from '../../utils/launch';
import { chosenRuntime } from '../../utils/runtimes';
import { HealthLabel } from '../../components/HealthLabel';
import { useI18n } from '../../i18n';

export function ServiceRow({
  svc,
  project,
  projectBranch,
  snapshots,
  branches,
  phaseOf,
  onSelectService,
  onShowFailure,
  jdks,
  toolchains,
  selectedService,
  handleStart,
  handleStop,
  setCtxMenu,
}: DockState & { svc: Service; project: Project; projectBranch: string | null }) {
  const { t } = useI18n();
  const snap = snapshots[svc.id];
  const status = snap?.status ?? 'stopped';
  const isRunning = status === 'running' || status === 'starting';
  const isSelected = selectedService?.id === svc.id;
  const isJava = svc.kind.startsWith('java_');
  const jdkInfo = isJava ? resolveJdkForDisplay(svc, project, jdks) : null;
  const runtime = chosenRuntime(svc, project, toolchains);
  const activePort = snap?.detected_ports?.[0];
  const shownPort = activePort ?? svc.expected_port;
  // Already shown on the project line unless this service differs from it.
  const branch = serviceBranch(svc.id, snap, branches);
  const ownBranch = branch && branch.name !== projectBranch ? branch : null;
  const phase = phaseOf(svc);
  const failed = status === 'crashed';
  const label = phase ? phaseLabel(phase) : statusLabel(status);
  const memText = isRunning ? formatMemoryMb(snap?.memory_mb) : '';

  return (
    <div
      key={svc.id}
      onClick={() => (failed ? onShowFailure(svc.id) : onSelectService(svc.id))}
      onContextMenu={(e) => {
        e.preventDefault();
        onSelectService(svc.id);
        setCtxMenu({
          x: Math.min(e.clientX, window.innerWidth - 220),
          y: Math.min(e.clientY, window.innerHeight - 260),
          service: svc,
        });
      }}
      data-selected={isSelected}
      className="service-row"
      title={svc.name + ' · ' + label}
    >
      <ServiceIconBadge
        kind={svc.kind}
        status={isPending(phase) && isRunning ? 'starting' : status}
        size="sm"
      />

      <div className="min-w-0 flex-1">
        <div className="flex items-center gap-1.5">
          {/* Keyboard target for the row; its click bubbles to the row handler. */}
          <button
            type="button"
            data-row-focus={svc.id}
            aria-description={label}
            aria-current={isSelected || undefined}
            className="truncate text-left text-sm font-medium leading-tight text-[var(--ds-fg)] outline-none cursor-pointer"
          >
            {svc.name}
          </button>
          {ownBranch && <BranchLabel branch={ownBranch} running={isRunning} iconOnly />}
          {snap?.health && (
            <span className="shrink-0 text-2xs">
              <HealthLabel sample={snap.health} compact />
            </span>
          )}
          {!!snap?.log_stats?.error_count && (
            <span
              title={t('row.errorCountTitle')}
              className="shrink-0 text-2xs text-[var(--ds-danger-text)]"
            >
              E {snap.log_stats.error_count}
            </span>
          )}
          {!!snap?.log_stats?.warn_count && (
            <span
              title={t('row.warnCountTitle')}
              className="shrink-0 text-2xs text-[var(--ds-warn-text)]"
            >
              W {snap.log_stats.warn_count}
            </span>
          )}
          {isRunning && snap?.stale_reason && (
            <span
              title={snap.stale_reason}
              className="inline-block h-1.5 w-1.5 shrink-0 rounded-full bg-[var(--ds-warn)]"
            />
          )}
        </div>
        <div className="mt-1 flex items-center gap-1 overflow-hidden text-2xs leading-none text-[var(--ds-fg-3)]">
          {phase ? (
            <span
              className={`truncate font-medium ${
                failed
                  ? 'text-[var(--ds-danger-text)]'
                  : isPending(phase)
                    ? 'text-[var(--ds-warn-text)]'
                    : 'text-[var(--ds-ok-text)]'
              }`}
            >
              {phaseLabel(phase)}
              {failed && snap?.exit_code != null && ` · exit ${snap.exit_code}`}
            </span>
          ) : shownPort ? (
            <span
              className={`shrink-0 tabular-nums font-mono-code ${
                activePort || (isRunning && snap?.ready_at) ? 'font-medium text-[var(--ds-ok-text)]' : ''
              }`}
            >
              :{shownPort}
            </span>
          ) : (
            <span className="shrink-0">{shortKindLabel(svc.kind)}</span>
          )}
          {!phase && jdkInfo?.tc && (
            <>
              <span className="shrink-0">·</span>
              <span
                className={`truncate font-mono-code ${
                  jdkInfo.source === 'service' ? 'text-[var(--ds-warn-text)]' : ''
                }`}
              >
                {shortJdkBadge(jdkInfo.tc)}
              </span>
            </>
          )}
          {!phase && !jdkInfo?.tc && shownPort && (
            <>
              <span className="shrink-0">·</span>
              {runtime ? (
                <span
                  title={runtime.name}
                  className={`truncate font-mono-code ${runtime.own ? 'text-[var(--ds-warn-text)]' : ''}`}
                >
                  {runtime.badge}
                </span>
              ) : (
                <span className="shrink-0">{shortKindLabel(svc.kind)}</span>
              )}
            </>
          )}
          {memText && (
            <span className="ml-auto shrink-0 tabular-nums font-mono-code text-[var(--ds-fg-2)]">
              {memText}
            </span>
          )}
        </div>
      </div>
      <div
        className="service-quick"
        data-visible={isRunning || isSelected || status === 'stopping'}
      >
        {status === 'stopping' ? (
          <LoaderCircle className="m-1.5 size-4 animate-spin" aria-label={t('row.stoppingAria')} />
        ) : isRunning ? (
          <button
            type="button"
            onClick={(e) => {
              e.stopPropagation();
              handleStop(svc);
            }}
            title={t('row.stopService')}
            aria-label={t('row.stopService')}
            className="flex h-7 w-7 items-center justify-center rounded-sm text-[var(--ds-fg-2)] [@media(hover:hover)]:hover:bg-[var(--ds-danger-soft)] [@media(hover:hover)]:hover:text-[var(--ds-danger-text)] active:scale-95 transition-[transform,background-color,color] duration-150 cursor-pointer"
          >
            {isPending(phase) ? (
              <LoaderCircle className="size-4 animate-spin text-[var(--ds-warn-text)]" />
            ) : (
              <Square className="h-3 w-3 fill-current" />
            )}
          </button>
        ) : (
          <button
            type="button"
            onClick={(e) => {
              e.stopPropagation();
              handleStart(svc);
            }}
            title={t('row.startService')}
            aria-label={t('row.startService')}
            className="flex h-7 w-7 items-center justify-center rounded-sm text-[var(--ds-ok-text)] [@media(hover:hover)]:hover:bg-[var(--ds-ok-soft)] active:scale-95 transition-[transform,background-color] duration-150 cursor-pointer"
          >
            <Play className="h-3.5 w-3.5 translate-x-[0.5px] fill-current" />
          </button>
        )}
      </div>
    </div>
  );
}

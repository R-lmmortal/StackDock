import type { DockState } from './useDockState';
import { FolderOpen, Hammer, Play, RefreshCw, RotateCw, Square, Trash2 } from 'lucide-react';
import { isTauriRuntime } from '../../api';
import { useI18n } from '../../i18n';

export function RowActions({
  snapshots,
  handleStart,
  handleStop,
  handleRestart,
  handleBuildAction,
  handleDeleteService,
  handleOpenDir,
  ctxMenu,
  setCtxMenu,
}: DockState) {
  const { t } = useI18n();
  return (
    <>
      {/* Right-click Apple Context Menu on Service List Rows */}
      {ctxMenu && (
        <div
          style={{
            left: ctxMenu.x,
            top: ctxMenu.y,
            boxShadow: 'var(--ds-workspace-shadow)',
          }}
          onMouseDown={(e) => e.stopPropagation()}
          className="mac-glass animate-toast-in fixed z-50 w-[204px] overflow-hidden rounded-lg border border-[var(--ds-hairline-strong)] p-1.5 text-xs"
        >
          {(() => {
            const svc = ctxMenu.service;
            const st = snapshots[svc.id]?.status;
            const running = st === 'running' || st === 'starting';
            const canBuild =
              svc.kind === 'java_maven' ||
              svc.kind === 'java_gradle' ||
              svc.kind === 'node' ||
              svc.kind === 'python' ||
              svc.kind === 'go' ||
              Boolean(svc.pre_command);

            return (
              <>
                <div className="truncate px-2.5 py-1 text-2xs font-medium text-[var(--ds-fg-3)]">
                  {svc.name}
                </div>
                {running ? (
                  <>
                    <button
                      type="button"
                      onClick={() => {
                        setCtxMenu(null);
                        handleRestart(svc);
                      }}
                      className="flex w-full items-center gap-2 rounded-sm px-2.5 py-1.5 text-left text-[var(--ds-fg)] [@media(hover:hover)]:hover:bg-[var(--ds-hover)] cursor-pointer"
                    >
                      <RotateCw className="h-3.5 w-3.5 text-[var(--ds-fg-2)]" />
                      {t('row.restartService')}
                    </button>
                    <button
                      type="button"
                      onClick={() => {
                        setCtxMenu(null);
                        handleStop(svc);
                      }}
                      className="flex w-full items-center gap-2 rounded-sm px-2.5 py-1.5 text-left text-[var(--ds-fg)] [@media(hover:hover)]:hover:bg-[var(--ds-danger-soft)] [@media(hover:hover)]:hover:text-[var(--ds-danger-text)] cursor-pointer"
                    >
                      <Square className="h-3 w-3 fill-current" />
                      {t('row.stopService')}
                    </button>
                  </>
                ) : (
                  <button
                    type="button"
                    onClick={() => {
                      setCtxMenu(null);
                      handleStart(svc);
                    }}
                    className="flex w-full items-center gap-2 rounded-sm px-2.5 py-1.5 text-left text-[var(--ds-ok-text)] [@media(hover:hover)]:hover:bg-[var(--ds-ok-soft)] cursor-pointer"
                  >
                    <Play className="h-3.5 w-3.5 fill-current" />
                    {t('row.startService')}
                  </button>
                )}

                {canBuild && (
                  <>
                    <div className="my-1 h-px bg-[var(--ds-hairline)]" />
                    <button
                      type="button"
                      onClick={() => {
                        setCtxMenu(null);
                        handleBuildAction(svc, running ? 'build_and_restart' : 'build_and_start');
                      }}
                      className="flex w-full items-center gap-2 rounded-sm px-2.5 py-1.5 text-left text-[var(--ds-fg)] [@media(hover:hover)]:hover:bg-[var(--ds-hover)] cursor-pointer"
                    >
                      <Hammer className="h-3.5 w-3.5 text-[var(--ds-fg-2)]" />
                      {running ? t('row.buildAndRestart') : t('row.buildAndStart')}
                    </button>
                    <button
                      type="button"
                      onClick={() => {
                        setCtxMenu(null);
                        handleBuildAction(svc, 'refresh_deps');
                      }}
                      className="flex w-full items-center gap-2 rounded-sm px-2.5 py-1.5 text-left text-[var(--ds-fg)] [@media(hover:hover)]:hover:bg-[var(--ds-hover)] cursor-pointer"
                    >
                      <RefreshCw className="h-3.5 w-3.5 text-[var(--ds-fg-2)]" />
                      {t('row.refreshDepsBuild')}
                    </button>
                  </>
                )}

                {isTauriRuntime() && (
                  <>
                    <div className="my-1 h-px bg-[var(--ds-hairline)]" />
                    <button
                      type="button"
                      onClick={() => {
                        setCtxMenu(null);
                        handleOpenDir(svc.working_dir);
                      }}
                      className="flex w-full items-center gap-2 rounded-sm px-2.5 py-1.5 text-left text-[var(--ds-fg)] [@media(hover:hover)]:hover:bg-[var(--ds-hover)] cursor-pointer"
                    >
                      <FolderOpen className="h-3.5 w-3.5 text-[var(--ds-fg-2)]" />
                      {t('row.openWorkingDir')}
                    </button>
                  </>
                )}

                <div className="my-1 h-px bg-[var(--ds-hairline)]" />
                <button
                  type="button"
                  onClick={() => {
                    setCtxMenu(null);
                    handleDeleteService(svc);
                  }}
                  className="flex w-full items-center gap-2 rounded-sm px-2.5 py-1.5 text-left text-[var(--ds-danger-text)] [@media(hover:hover)]:hover:bg-[var(--ds-danger-soft)] cursor-pointer"
                >
                  <Trash2 className="h-3.5 w-3.5" />
                  {t('row.removeModule')}
                </button>
              </>
            );
          })()}
        </div>
      )}
    </>
  );
}

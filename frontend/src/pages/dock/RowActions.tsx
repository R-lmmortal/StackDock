import type { DockState } from './useDockState';
import { FolderOpen, Hammer, Play, RefreshCw, RotateCw, Square, Trash2 } from 'lucide-react';
import { isTauriRuntime } from '../../api';
import { ConfirmMenuItem, menuClass, MenuDivider, MenuItem } from '../../components/Menu';
import { useI18n } from '../../i18n';
import { canBuild } from './labels';

/** Context menu of a service row. */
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
  if (!ctxMenu) return null;
  const { service, x, y } = ctxMenu;
  const status = snapshots[service.id]?.status;
  const running = status === 'running' || status === 'starting';
  const run = (action: () => void) => () => {
    setCtxMenu(null);
    action();
  };
  return (
    <div
      role="menu"
      aria-label={service.name}
      style={{ left: x, top: y }}
      onMouseDown={(e) => e.stopPropagation()}
      className={`${menuClass} fixed z-50 w-[204px]`}
    >
      <div className="truncate px-2.5 py-1 text-2xs font-medium text-[var(--ds-fg-3)]">
        {service.name}
      </div>
      {running ? (
        <>
          <MenuItem icon={RotateCw} onClick={run(() => handleRestart(service))}>
            {t('row.restartService')}
          </MenuItem>
          <MenuItem icon={Square} tone="stop" filled onClick={run(() => handleStop(service))}>
            {t('row.stopService')}
          </MenuItem>
        </>
      ) : (
        <MenuItem icon={Play} tone="ok" filled onClick={run(() => handleStart(service))}>
          {t('row.startService')}
        </MenuItem>
      )}

      {canBuild(service) && (
        <>
          <MenuDivider />
          <MenuItem
            icon={Hammer}
            onClick={run(() =>
              handleBuildAction(service, running ? 'build_and_restart' : 'build_and_start'),
            )}
          >
            {running ? t('row.buildAndRestart') : t('row.buildAndStart')}
          </MenuItem>
          <MenuItem
            icon={RefreshCw}
            onClick={run(() => handleBuildAction(service, 'refresh_deps'))}
          >
            {t('row.refreshDepsBuild')}
          </MenuItem>
        </>
      )}

      {isTauriRuntime() && (
        <>
          <MenuDivider />
          <MenuItem icon={FolderOpen} onClick={run(() => handleOpenDir(service.working_dir))}>
            {t('row.openWorkingDir')}
          </MenuItem>
        </>
      )}

      <MenuDivider />
      <ConfirmMenuItem
        icon={Trash2}
        confirmLabel={t('common.confirmRemoveQuestion')}
        onConfirm={run(() => handleDeleteService(service))}
      >
        {t('row.removeModule')}
      </ConfirmMenuItem>
    </div>
  );
}

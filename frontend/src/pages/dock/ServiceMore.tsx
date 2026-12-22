import React from 'react';
import { Ellipsis, FolderOpen, Layers, Trash2 } from 'lucide-react';
import { isTauriRuntime } from '../../api';
import { ConfirmMenuItem, menuClass, MenuDivider, MenuItem } from '../../components/Menu';
import { Button } from '../../components/UiPrimitives';
import type { DockState } from './useDockState';
import { useI18n } from '../../i18n';

function MenuActions(props: DockState & { close: () => void }) {
  const { t } = useI18n();
  const {
    selectedService: service,
    handleOpenDir,
    onOpenWorkflow,
    handleDeleteService,
    close,
  } = props;
  if (!service) return null;
  const run = (action: () => void) => {
    close();
    action();
  };
  return (
    <div role="menu" className={`${menuClass} absolute right-0 z-40 mt-1.5 w-[168px]`}>
      {isTauriRuntime() && (
        <MenuItem
          icon={FolderOpen}
          title={service.working_dir}
          onClick={() => run(() => handleOpenDir(service.working_dir))}
        >
          {t('row.openWorkingDir')}
        </MenuItem>
      )}
      <MenuItem icon={Layers} onClick={() => run(onOpenWorkflow)}>
        {t('topbar.workflow')}
      </MenuItem>
      <MenuDivider />
      <ConfirmMenuItem
        icon={Trash2}
        confirmLabel={t('common.confirmRemoveQuestion')}
        onConfirm={() => run(() => handleDeleteService(service))}
      >
        {t('more.removeService')}
      </ConfirmMenuItem>
    </div>
  );
}

export function ServiceMore(props: DockState) {
  const { t } = useI18n();
  const { open, setOpen, root } = useMoreMenu();
  return (
    <div
      ref={root}
      className="relative"
      onBlur={(e) => {
        if (!e.currentTarget.contains(e.relatedTarget)) setOpen(false);
      }}
      onKeyDown={(e) => {
        if (e.key !== 'Escape' || !open) return;
        e.stopPropagation();
        setOpen(false);
        root.current?.querySelector('button')?.focus();
      }}
    >
      <Button
        size="sm"
        variant="ghost"
        className="px-2"
        title={t('more.title')}
        aria-label={t('more.title')}
        aria-haspopup="menu"
        aria-expanded={open}
        onClick={() => setOpen((v) => !v)}
      >
        <Ellipsis size={16} />
      </Button>
      {open && <MenuActions {...props} close={() => setOpen(false)} />}
    </div>
  );
}

function useMoreMenu() {
  const [open, setOpen] = React.useState(false);
  const root = React.useRef<HTMLDivElement>(null);
  React.useEffect(() => {
    if (!open) return;
    const outside = (e: PointerEvent) => {
      if (!root.current?.contains(e.target as Node)) setOpen(false);
    };
    document.addEventListener('pointerdown', outside);
    return () => document.removeEventListener('pointerdown', outside);
  }, [open]);
  return { open, setOpen, root };
}

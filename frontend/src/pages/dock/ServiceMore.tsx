import React from 'react';
import { Ellipsis, FolderOpen, Layers } from 'lucide-react';
import { isTauriRuntime } from '../../api';
import { Button, ConfirmDeleteButton } from '../../components/UiPrimitives';
import type { DockState } from './useDockState';
import { useI18n } from '../../i18n';

function MenuActions(props: DockState & { close: () => void }) {
  const { t } = useI18n();
  const { selectedService: service, handleOpenDir, onOpenWorkflow, handleDeleteService, close } = props;
  if (!service) return null;
  const run = (action: () => void) => {
    close();
    action();
  };
  return (
    <div className="service-more">
      {isTauriRuntime() && (
        <Button
          size="sm"
          variant="ghost"
          title={service.working_dir}
          onClick={() => run(() => handleOpenDir(service.working_dir))}
        >
          <FolderOpen size={14} />
          {t('row.openWorkingDir')}
        </Button>
      )}
      <Button size="sm" variant="ghost" onClick={() => run(onOpenWorkflow)}>
        <Layers size={14} />
        {t('topbar.workflow')}
      </Button>
      <hr className="my-1 border-[var(--ds-hairline)]" />
      <ConfirmDeleteButton
        size="sm"
        label={t('more.removeService')}
        confirmLabel={t('common.confirmRemoveQuestion')}
        onConfirm={() => run(() => handleDeleteService(service))}
      />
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

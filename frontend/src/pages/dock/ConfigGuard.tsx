import React from 'react';
import { emit } from '@tauri-apps/api/event';
import { isTauriRuntime } from '../../api';
import { Button } from '../../components/UiPrimitives';
import { useI18n } from '../../i18n';

type Navigation = () => void;
// 单窗口只有一个活动编辑器。卸载后立即解除拦截，不保留任何表单数据。
let intercept: ((next: Navigation) => void) | undefined;

export function leaveConfig(next: Navigation) {
  if (intercept) intercept(next);
  else next();
}

function warnBeforeReload(event: BeforeUnloadEvent) {
  event.preventDefault();
  event.returnValue = true;
}

export function useLeaveConfig(dirty: boolean, saving: boolean) {
  const [pending, setPending] = React.useState<Navigation | null>(null);
  React.useLayoutEffect(() => {
    if (!dirty && !saving) return;
    intercept = (next) => {
      if (!saving) setPending((prev) => prev ?? next);
    };
    return () => {
      intercept = undefined;
    };
  }, [dirty, saving]);

  const protect = dirty || saving;
  React.useLayoutEffect(() => {
    if (!protect) return;
    if (!isTauriRuntime()) {
      window.addEventListener('beforeunload', warnBeforeReload);
      return () => window.removeEventListener('beforeunload', warnBeforeReload);
    }
    void emit('service-config-dirty', true);
    return () => {
      void emit('service-config-dirty', false);
    };
  }, [protect]);
  return { pending, cancel: () => setPending(null) };
}

type LeaveDialogProps = {
  guard: ReturnType<typeof useLeaveConfig>;
  save: () => Promise<boolean>;
  saving: boolean;
};

export function LeaveDialog({ guard, save, saving }: LeaveDialogProps) {
  const { t } = useI18n();
  const ref = React.useRef<HTMLDialogElement>(null);
  const { pending, cancel } = guard;
  React.useLayoutEffect(() => {
    if (pending) ref.current?.showModal();
  }, [pending]);
  if (!pending) return null;
  function proceed() {
    cancel();
    pending?.();
  }
  async function saveAndLeave() {
    if (await save()) proceed();
    else cancel();
  }
  return (
    <dialog
      ref={ref}
      aria-labelledby="leave-config-title"
      onCancel={(event) => {
        event.preventDefault();
        if (!saving) cancel();
      }}
      className="m-auto rounded-xl border border-[var(--ds-hairline)] bg-[var(--ds-surface)] p-5 text-[var(--ds-fg)] shadow-xl backdrop:bg-black/40"
    >
      <h3 id="leave-config-title" className="text-sm font-semibold">
        {t('configGuard.title')}
      </h3>
      <p className="mt-2 text-xs text-[var(--ds-fg-2)]">{t('configGuard.message')}</p>
      <div className="mt-5 flex gap-2">
        <Button type="button" disabled={saving} onClick={cancel}>
          {t('configGuard.keepEditing')}
        </Button>
        <Button type="button" variant="stop" disabled={saving} onClick={proceed}>
          {t('configGuard.discard')}
        </Button>
        <Button type="button" variant="accent" disabled={saving} onClick={saveAndLeave}>
          {saving ? t('common.saving') : t('configGuard.saveAndLeave')}
        </Button>
      </div>
    </dialog>
  );
}

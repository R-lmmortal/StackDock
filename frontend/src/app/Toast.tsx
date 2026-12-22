/** Floating status messages in the bottom-right corner, newest at the bottom. */
import { X } from 'lucide-react';
import { StatusDot } from '../components/UiPrimitives';
import { useI18n } from '../i18n';
import type { ToastState } from './useToasts';

function Toast({ toast, onClose }: { toast: ToastState; onClose: () => void }) {
  const { t } = useI18n();
  const { action } = toast;
  const error = toast.tone === 'error';
  return (
    <div
      role={error ? 'alert' : 'status'}
      className={`bg-[var(--ds-surface-raised)] shadow-[var(--ds-workspace-shadow)] animate-toast-in pointer-events-auto flex shrink-0 items-center gap-2.5 rounded-lg border px-3.5 py-2.5 text-sm font-medium ${
        error
          ? 'border-[var(--ds-danger)]/35 text-[var(--ds-danger-text)]'
          : 'border-[var(--ds-hairline-strong)] text-[var(--ds-fg)]'
      }`}
    >
      <StatusDot tone={error ? 'danger' : 'ok'} />
      <span className="line-clamp-4 min-w-0 [overflow-wrap:anywhere]" title={toast.msg}>
        {toast.msg}
      </span>
      {action && (
        <button
          type="button"
          onClick={() => {
            onClose();
            action.run();
          }}
          className="ml-1 shrink-0 rounded-sm px-2 py-1 text-xs text-[var(--ds-accent-text)] [@media(hover:hover)]:hover:bg-[var(--ds-hover)] cursor-pointer"
        >
          {action.label}
        </button>
      )}
      <button
        type="button"
        onClick={onClose}
        aria-label={t('common.close')}
        className="ml-auto shrink-0 rounded-full p-0.5 text-[var(--ds-fg-3)] [@media(hover:hover)]:hover:text-[var(--ds-fg)] cursor-pointer"
      >
        <X className="h-3.5 w-3.5" />
      </button>
    </div>
  );
}

export function Toasts({
  toasts,
  onClose,
}: {
  toasts: ToastState[];
  onClose: (id: number) => void;
}) {
  if (!toasts.length) return null;
  return (
    <div className="pointer-events-none fixed right-5 bottom-16 z-50 flex max-h-[60vh] max-w-[min(420px,90vw)] flex-col items-end gap-2 overflow-y-auto md:bottom-5">
      {toasts.map((toast) => (
        <Toast key={toast.id} toast={toast} onClose={() => onClose(toast.id)} />
      ))}
    </div>
  );
}

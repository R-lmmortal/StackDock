/** Floating status toast in the bottom-right corner. */
import { X } from 'lucide-react';
import { StatusDot } from '../components/UiPrimitives';
import { useI18n } from '../i18n';

export interface ToastState {
  msg: string;
  tone: 'ok' | 'error';
}

export function Toast({ toast, onClose }: { toast: ToastState; onClose: () => void }) {
  const { t } = useI18n();
  return (
    <div
      role="status"
      className={`mac-glass shadow-[var(--ds-workspace-shadow)] animate-toast-in fixed right-5 bottom-16 z-50 flex items-center gap-2.5 rounded-lg border px-3.5 py-2.5 text-sm font-medium md:bottom-5 ${
        toast.tone === 'error'
          ? 'border-[var(--ds-danger)]/35 text-[var(--ds-danger-text)]'
          : 'border-[var(--ds-hairline-strong)] text-[var(--ds-fg)]'
      }`}
    >
      <StatusDot tone={toast.tone === 'error' ? 'danger' : 'ok'} />
      <span>{toast.msg}</span>
      <button
        type="button"
        onClick={onClose}
        aria-label={t('common.close')}
        className="ml-1 rounded-full p-0.5 text-[var(--ds-fg-3)] [@media(hover:hover)]:hover:text-[var(--ds-fg)] cursor-pointer"
      >
        <X className="h-3.5 w-3.5" />
      </button>
    </div>
  );
}

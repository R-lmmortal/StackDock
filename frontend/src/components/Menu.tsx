/** Shared look of popup menus: the row context menu, build actions and "more" menus. */
import React from 'react';
import { useConfirmClick } from './UiPrimitives';

export const menuClass =
  'mac-glass shadow-[var(--ds-workspace-shadow)] animate-toast-in overflow-hidden rounded-lg border border-[var(--ds-hairline-strong)] p-1.5 text-xs';

const TONES = {
  neutral: 'text-[var(--ds-fg)] [@media(hover:hover)]:hover:bg-[var(--ds-hover)]',
  ok: 'text-[var(--ds-ok-text)] [@media(hover:hover)]:hover:bg-[var(--ds-ok-soft)]',
  stop: 'text-[var(--ds-fg)] [@media(hover:hover)]:hover:bg-[var(--ds-danger-soft)] [@media(hover:hover)]:hover:text-[var(--ds-danger-text)]',
  danger: 'text-[var(--ds-danger-text)] [@media(hover:hover)]:hover:bg-[var(--ds-danger-soft)]',
};

export function MenuItem({
  icon: Icon,
  tone = 'neutral',
  filled = false,
  hint,
  className = '',
  children,
  ...props
}: React.ButtonHTMLAttributes<HTMLButtonElement> & {
  icon: React.ComponentType<{ className?: string }>;
  tone?: keyof typeof TONES;
  filled?: boolean;
  hint?: string;
}) {
  return (
    <button
      type="button"
      role="menuitem"
      className={`flex w-full gap-2.5 rounded-sm px-2.5 py-1.5 text-left cursor-pointer ${
        hint ? 'items-start' : 'items-center'
      } ${TONES[tone]} ${className}`}
      {...props}
    >
      <Icon
        className={`h-3.5 w-3.5 shrink-0 ${hint ? 'mt-0.5' : ''} ${filled ? 'fill-current' : ''} ${
          tone === 'neutral' ? 'text-[var(--ds-fg-2)]' : ''
        }`}
      />
      <span className="min-w-0">
        <span className={hint ? 'block font-medium' : ''}>{children}</span>
        {hint && <span className="block text-2xs text-[var(--ds-fg-3)]">{hint}</span>}
      </span>
    </button>
  );
}

/** A destructive item: the first click asks, the second one acts. */
export function ConfirmMenuItem({
  confirmLabel,
  onConfirm,
  children,
  ...props
}: Omit<React.ComponentProps<typeof MenuItem>, 'onClick' | 'onBlur' | 'tone'> & {
  confirmLabel: string;
  onConfirm: () => void;
}) {
  const { armed, click, disarm } = useConfirmClick(onConfirm);
  return (
    <MenuItem
      {...props}
      tone="danger"
      onClick={click}
      onBlur={disarm}
      className={armed ? 'bg-[var(--ds-danger-soft)] font-medium' : ''}
    >
      {armed ? confirmLabel : children}
    </MenuItem>
  );
}

export function MenuDivider() {
  return <div role="separator" className="my-1 h-px bg-[var(--ds-hairline)]" />;
}

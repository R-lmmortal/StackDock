import React from 'react';
import type { LucideIcon } from 'lucide-react';

/** Shown in place of content that does not exist yet, with the actions that would create it. */
export function EmptyState({
  icon: Icon,
  title,
  hint,
  children,
}: {
  icon: LucideIcon;
  title: string;
  hint?: string;
  children?: React.ReactNode;
}) {
  return (
    <div className="flex flex-col items-center justify-center px-6 py-10 text-center">
      <span className="flex h-10 w-10 items-center justify-center rounded-lg bg-[var(--ds-surface)] text-[var(--ds-fg-3)] ring-1 ring-inset ring-[var(--ds-hairline)]">
        <Icon className="h-[18px] w-[18px]" />
      </span>
      <p className="mt-3 text-sm font-semibold text-[var(--ds-fg)]">{title}</p>
      {hint && (
        <p className="mt-1 max-w-[460px] text-xs leading-relaxed text-[var(--ds-fg-3)]">{hint}</p>
      )}
      {children && (
        <div className="mt-4 flex flex-wrap items-center justify-center gap-2">{children}</div>
      )}
    </div>
  );
}

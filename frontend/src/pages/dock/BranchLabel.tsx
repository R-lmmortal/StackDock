import { GitBranch } from 'lucide-react';
import type { ServiceBranch } from '../../utils/branches';
import { useI18n } from '../../i18n';

export function BranchLabel({
  branch,
  running = false,
  iconOnly = false,
  className = '',
}: {
  branch: ServiceBranch;
  running?: boolean;
  /** Only the icon, with the names in its tooltip. */
  iconOnly?: boolean;
  className?: string;
}) {
  const { t } = useI18n();
  const { name, current } = branch;
  const title = current
    ? t('branch.switched', { name, current })
    : t(running ? 'branch.startedFrom' : 'branch.current', { name });
  if (iconOnly) {
    return (
      <span
        title={title}
        className={`shrink-0 ${current ? 'text-[var(--ds-warn-text)]' : 'text-[var(--ds-fg-3)]'} ${className}`}
      >
        <GitBranch aria-hidden className="h-3 w-3" />
        <span className="sr-only">{title}</span>
      </span>
    );
  }
  return (
    <span
      title={title}
      className={`flex min-w-0 items-center gap-0.5 font-mono-code text-2xs font-normal ${
        current ? 'text-[var(--ds-warn-text)]' : 'text-[var(--ds-fg-3)]'
      } ${className}`}
    >
      <GitBranch aria-hidden className="h-3 w-3 shrink-0" />
      {/* The branch actually running matters most, so it keeps its width first. */}
      <span className={current ? 'max-w-[60%] shrink-0 truncate' : 'truncate'}>{name}</span>
      {current && (
        <>
          <span aria-hidden className="shrink-0">
            →
          </span>
          <span className="truncate">{current}</span>
          <span className="sr-only">{title}</span>
        </>
      )}
    </span>
  );
}

import { LoaderCircle } from 'lucide-react';
import type { LaunchProgress, Project } from '../api';
import { useI18n } from '../i18n';

/** Progress of group launches, for the pages that do not show the service list. */
export function LaunchStatus({
  projects,
  batches,
}: {
  projects: Project[];
  batches: LaunchProgress[];
}) {
  const { t } = useI18n();
  if (!batches.length) return null;
  return (
    <aside role="status" className="pointer-events-none fixed right-5 bottom-20 z-[80] flex w-80 max-w-[90vw] flex-col gap-2">
      {batches.map((batch) => (
        <section key={batch.project_id} className="mac-glass rounded-xl border border-[var(--ds-hairline-strong)] p-3.5 text-xs shadow-[var(--ds-workspace-shadow)]">
          <div className="flex items-center gap-2 font-medium">
            <LoaderCircle className="size-4 shrink-0 animate-spin text-[var(--ds-accent-text)]" />
            <span className="flex-1 truncate">{projects.find((p) => p.id === batch.project_id)?.name}</span>
            <span className="tabular-nums">{t('launch.tier', { tier: batch.tier, total: batch.total })}</span>
          </div>
          <div className="my-2 h-1 overflow-hidden rounded-full bg-[var(--ds-hairline)]">
            <div className="h-full bg-[var(--ds-accent-text)]" style={{ width: (100 * batch.tier / batch.total) + '%' }} />
          </div>
          <div className="line-clamp-2 break-words text-[var(--ds-fg-2)]">
            {batch.waiting || t('launch.starting', { names: batch.services.join(', ') })}
          </div>
        </section>
      ))}
    </aside>
  );
}

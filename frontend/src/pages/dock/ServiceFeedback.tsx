import React from 'react';
import { TriangleAlert } from 'lucide-react';
import { HealthLabel } from '../../components/HealthLabel';
import { api } from '../../api';
import { Button } from '../../components/UiPrimitives';
import { useI18n } from '../../i18n';
import { diagnoseFailure } from '../../utils/diagnostics';
import type { DockState } from './useDockState';

export function ServiceFeedback({ selectedService, selectedSnap, rawLogs, detailTab, setDetailTab,
  logNav, setLogSearch, setLevelFilter, onToast }: DockState) {
  const { t } = useI18n();
  const status = selectedSnap?.status ?? 'stopped';
  const finding = React.useMemo(() => diagnoseFailure(rawLogs, status), [rawLogs, status]);
  const [issues, setIssues] = React.useState<string[]>();
  const [busy, setBusy] = React.useState(false);
  if (!selectedService || logNav.focused || detailTab === 'config') return null;
  const id = selectedService.id;
  async function inspect() {
    setBusy(true);
    try {
      setIssues(await api.diagnose(id));
    } catch (err) {
      onToast(err instanceof Error ? err.message : String(err), 'error');
    } finally {
      setBusy(false);
    }
  }
  if (selectedSnap?.health) {
    return (
      <div className="mb-2 flex shrink-0 text-xs">
        <HealthLabel sample={selectedSnap.health} />
      </div>
    );
  }
  if (!finding) return null;
  return (
    <section className="mb-2 max-h-40 shrink-0 space-y-1.5 overflow-auto rounded-lg border border-[var(--ds-hairline)] bg-[var(--ds-surface)] px-3 py-2 text-xs">
      <div className="flex items-center gap-2">
        <TriangleAlert className="size-3.5 shrink-0 text-[var(--ds-warn-text)]" />
        <strong className="mr-auto">{t('diagnosis.title')}</strong>
        {finding.seq !== null && (
          <Button size="xs" variant="ghost" onClick={() => {
            setLogSearch('');
            setLevelFilter('all');
            setDetailTab('logs');
            logNav.jump(finding.seq!);
          }}>{t('diagnosis.locate', { seq: finding.seq })}</Button>
        )}
        <Button size="xs" disabled={busy} onClick={inspect}>{t('rules.diagnoseBtn')}</Button>
      </div>
      <p className="leading-relaxed text-[var(--ds-fg-2)]">{t(`diagnosis.${finding.key}`)}</p>
      {issues && <p className="break-words text-[var(--ds-fg-2)]">{issues.join(' · ') || t('rules.diagnoseOk')}</p>}
    </section>
  );
}

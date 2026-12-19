import { Activity } from 'lucide-react';
import type { HealthSample } from '../api';
import { formatLocaleClock, useI18n } from '../i18n';

export function HealthLabel({ sample, compact }: { sample: HealthSample; compact?: boolean }) {
  const { t } = useI18n();
  const tone = sample.unhealthy ? 'text-[var(--ds-danger-text)]'
    : sample.failures ? 'text-[var(--ds-warn-text)]' : 'text-[var(--ds-ok-text)]';
  const status = t(sample.unhealthy ? 'health.bad' : sample.failures ? 'health.pending' : 'health.good');
  const text = [
    status, (sample.http ? 'HTTP' : 'TCP') + ' :' + sample.port,
    sample.code ?? (sample.reason && t(`health.${sample.reason}`)),
    sample.reason !== 'listener' && sample.latency_ms + ' ms',
    sample.failures > 0 && t('health.failures', { count: sample.failures }),
    formatLocaleClock(sample.checked_at),
  ].filter(Boolean).join(' · ');
  return (
    <span title={text} className={`inline-flex min-w-0 items-center gap-1 tabular-nums ${tone}`}>
      <Activity className="size-3 shrink-0" />
      <span className="truncate">{compact ? status : text}</span>
    </span>
  );
}

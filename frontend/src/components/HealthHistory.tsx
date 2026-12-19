import React from 'react';
import type { HealthSample } from '../api';
import { formatLocaleClock, useI18n } from '../i18n';
import { recentHealth, summarizeHealth } from '../utils/health';
import { HealthLabel } from './HealthLabel';

export function HealthHistory({ history, current, running }: {
  history: HealthSample[];
  current?: HealthSample | null;
  running: boolean;
}) {
  const { t } = useI18n();
  const [selected, setSelected] = React.useState<string>();
  const samples = recentHealth(history, current);
  if (!samples.length) return null;
  const { failed, total, rate, latency } = summarizeHealth(samples);
  const index = samples.findIndex((s) => s.checked_at === selected);
  const position = index < 0 ? total - 1 : index;
  const point = samples[position];

  return (
    <section className="space-y-3 rounded-lg border border-[var(--ds-hairline)] bg-[var(--ds-surface-raised)] p-4 text-xs shadow-[var(--ds-card-shadow)]">
      <div className="flex flex-wrap items-center gap-x-4 gap-y-1 text-[var(--ds-fg-2)]">
        <h3 className="mr-auto font-semibold text-[var(--ds-fg)]">
          {t(running ? 'history.title' : 'history.previous', { total })}
        </h3>
        <span>{t('history.rate', { rate: rate ?? 0, failed })}</span>
        {latency !== null && <span>{t('history.avg', { latency })}</span>}
      </div>
      <div className="relative rounded-sm focus-within:ring-2 focus-within:ring-[var(--ds-accent-text)]">
        <div className="flex h-6 gap-0.5" aria-hidden="true">
          {samples.map((s, i) => (
            <div key={s.checked_at} className={`min-w-0 flex-1 rounded-sm ${
              s.unhealthy ? 'bg-[var(--ds-danger)]' : s.failures ? 'bg-[var(--ds-warn)]' : 'bg-[var(--ds-ok)]'
            } ${position === i ? 'ring-1 ring-[var(--ds-fg)]' : 'opacity-65'}`} />
          ))}
        </div>
        <input className="absolute inset-0 h-full w-full cursor-pointer opacity-0"
          aria-label={t('history.inspect')}
          aria-valuetext={formatLocaleClock(point.checked_at) + ' · ' +
            (point.reason ? t(`health.${point.reason}`) : t('health.good')) + ' · ' + point.latency_ms + ' ms'}
          type="range" min={0} max={total - 1} value={position} disabled={total === 1}
          onChange={(event) => setSelected(samples[Number(event.target.value)].checked_at)}
          onPointerMove={(event) => {
            const rect = event.currentTarget.getBoundingClientRect();
            const i = Math.floor(total * (event.clientX - rect.left) / rect.width);
            setSelected(samples[i]?.checked_at);
          }}
          onPointerLeave={() => setSelected(undefined)}
          onBlur={() => setSelected(undefined)} />
      </div>
      <div className="flex flex-wrap items-center justify-between gap-2">
        <HealthLabel sample={point} />
        <span className="tabular-nums text-[var(--ds-fg-3)]">{position + 1} / {total}</span>
      </div>
    </section>
  );
}

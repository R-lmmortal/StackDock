import React from 'react';
import { api } from '../api';
import { Button, FieldLabel, inputClass, selectClass } from './UiPrimitives';
import { toggle } from '../utils/workflows';
import { useI18n } from '../i18n';

import { ServiceList } from './LaunchSets';
import type { SectionProps } from './Workflows';
export function Rules(props: SectionProps) {
  const { t } = useI18n();
  const [id, setId] = React.useState(
    props.services.find((s) => s.id === props.selected)?.id || props.services[0]?.id,
  );
  if (!id) return <p>{t('rules.addServiceFirst')}</p>;
  return (
    <>
      <select
        aria-label={t('rules.serviceAria')}
        className={selectClass}
        value={id}
        onChange={(e) => setId(e.target.value)}
      >
        {props.services.map((s) => (
          <option key={s.id} value={s.id}>
            {s.name}
          </option>
        ))}
      </select>
      <Rule key={id} {...props} id={id} />
    </>
  );
}

function Rule({ id, flow, save, services, toast }: SectionProps & { id: string }) {
  const { t } = useI18n();
  const [deps, setDeps] = React.useState(flow.requires[id] ?? []);
  const [external, setExternal] = React.useState(flow.external.includes(id));
  const [retry, setRetry] = React.useState(flow.retries[id] ?? 0);
  const [httpPath, setHttpPath] = React.useState(flow.probes?.[id]?.http_path ?? '');
  const [logPattern, setLogPattern] = React.useState(flow.probes?.[id]?.log_pattern ?? '');
  const [result, setResult] = React.useState<string[]>();
  async function diagnose() {
    try {
      setResult(await api.diagnose(id));
    } catch (e) {
      toast((e as Error).message, 'error');
    }
  }
  return (
    <>
      <p>{t('rules.depsTitle')}</p>
      <ServiceList services={services.filter((s) => s.id !== id)} ids={deps} change={setDeps} />
      <p className="text-xs leading-5 text-[var(--ds-fg-3)]">{t('rules.depsHint')}</p>
      <label className="flex gap-2">
        <input type="checkbox" checked={external} onChange={(e) => setExternal(e.target.checked)} />
        {t('rules.allowExternal')}
      </label>
      <label className="flex items-center gap-3">
        {t('rules.retryLabel')}
        <select
          className={selectClass + ' max-w-32'}
          value={retry}
          onChange={(e) => setRetry(Number(e.target.value))}
        >
          {[0, 1, 2, 3].map((n) => (
            <option key={n} value={n}>
              {n ? t('rules.retryTimes', { n }) : t('rules.retryOff')}
            </option>
          ))}
        </select>
      </label>
      <div className="space-y-2.5 rounded-lg bg-[var(--ds-surface)]/55 p-3.5 ring-1 ring-inset ring-[var(--ds-hairline)]">
        <p className="text-xs font-semibold text-[var(--ds-fg)]">{t('rules.probeTitle')}</p>
        <FieldLabel label={t('rules.httpProbeLabel')} hint={t('common.optional')}>
          <input
            value={httpPath}
            onChange={(e) => setHttpPath(e.target.value)}
            placeholder={t('rules.httpProbePlaceholder')}
            className={`${inputClass} font-mono-code`}
          />
        </FieldLabel>
        <FieldLabel label={t('rules.logProbeLabel')} hint={t('common.optional')}>
          <input
            value={logPattern}
            onChange={(e) => setLogPattern(e.target.value)}
            placeholder={t('rules.logProbePlaceholder')}
            className={`${inputClass} font-mono-code`}
          />
        </FieldLabel>
        <p className="text-xs leading-5 text-[var(--ds-fg-3)]">{t('rules.probeHint')}</p>
      </div>
      <div className="flex gap-2">
        <Button
          variant="primary"
          onClick={() => {
            const requires = { ...flow.requires };
            if (deps.length) requires[id] = deps;
            else delete requires[id];
            const probes = { ...(flow.probes ?? {}) };
            const cleanHttp = httpPath.trim();
            const cleanLog = logPattern.trim();
            if (cleanHttp || cleanLog) {
              probes[id] = { http_path: cleanHttp, log_pattern: cleanLog };
            } else {
              delete probes[id];
            }
            void save({
              ...flow,
              requires,
              probes,
              retries: { ...flow.retries, [id]: retry },
              external:
                flow.external.includes(id) === external ? flow.external : toggle(flow.external, id),
            });
          }}
        >
          {t('rules.saveBtn')}
        </Button>
        <Button onClick={diagnose}>{t('rules.diagnoseBtn')}</Button>
      </div>
      {result && (
        <div className="space-y-1 rounded-md bg-[var(--ds-surface)] p-3 text-xs">
          {result.length
            ? result.map((r, i) => <p key={i}>{r}</p>)
            : t('rules.diagnoseOk')}
        </div>
      )}
    </>
  );
}

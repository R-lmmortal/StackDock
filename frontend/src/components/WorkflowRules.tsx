import React from 'react';
import { api } from '../api';
import { Button, selectClass } from './UiPrimitives';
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
      <div className="flex gap-2">
        <Button
          variant="primary"
          onClick={() => {
            const requires = { ...flow.requires };
            if (deps.length) requires[id] = deps;
            else delete requires[id];
            void save({
              ...flow,
              requires,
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

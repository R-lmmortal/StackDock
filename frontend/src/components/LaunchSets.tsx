import React from 'react';
import { api, type Service } from '../api';
import { Button, ConfirmDeleteButton, inputClass } from './UiPrimitives';
import { toggle } from '../utils/workflows';
import { useI18n } from '../i18n';

import type { SectionProps } from './Workflows';
export function ServiceList({
  services,
  ids,
  change,
}: {
  services: Service[];
  ids: string[];
  change: (ids: string[]) => void;
}) {
  const { t } = useI18n();
  return (
    <div className="max-h-52 overflow-auto rounded-md border border-[var(--ds-hairline)]">
      {!services.length && <p className="p-3 text-xs text-[var(--ds-fg-3)]">{t('sets.noServices')}</p>}
      {services.map((s) => (
        <label
          key={s.id}
          className="flex cursor-pointer items-center gap-3 px-3 py-2 hover:bg-[var(--ds-hover)]"
        >
          <input
            type="checkbox"
            checked={ids.includes(s.id)}
            onChange={() => change(toggle(ids, s.id))}
          />
          <span className="flex-1 truncate">{s.name}</span>
          <span className="text-xs text-[var(--ds-fg-3)]">{s.expected_port || s.kind}</span>
        </label>
      ))}
    </div>
  );
}

export function Sets({ services, project, toast, flow, save, snapshots, openLogs }: SectionProps) {
  const { t } = useI18n();
  const [ids, change] = React.useState<string[]>([]);
  const [name, setName] = React.useState('');
  const [pending, setPending] = React.useState(false);
  const label = name.trim();
  const running = services
    .filter((s) => ['running', 'starting'].includes(snapshots[s.id]?.status))
    .map((s) => s.id);
  async function run(key: string, action: string) {
    setPending(true);
    try {
      await api.runSet(project, key, action);
      toast(t('sets.executed', { name: key }));
    } catch (e) {
      toast((e as Error).message, 'error');
    } finally {
      setPending(false);
    }
  }
  return (
    <>
      {Object.entries(flow.sets).map(([key, members]) => (
        <div key={key} className="rounded-md border border-[var(--ds-hairline)] p-3">
          <div className="mb-2 flex items-center gap-2">
            <strong className="min-w-0 flex-1 truncate">
              {key} · {members.length}
            </strong>
            <Button
              size="xs"
              variant="ghost"
              onClick={() => {
                setName(key);
                change(members);
              }}
            >
              {t('common.edit')}
            </Button>
            <ConfirmDeleteButton
              label={t('common.delete')}
              onConfirm={() => {
                const sets = { ...flow.sets };
                delete sets[key];
                void save({ ...flow, sets });
              }}
            />
          </div>
          <div className="flex gap-2">
            {Object.entries({
              start: t('header.start'),
              restart: t('header.restart'),
              stop: t('header.stop'),
            }).map(([action, title]) => (
              <Button size="xs" key={action} disabled={pending} onClick={() => run(key, action)}>
                {title}
              </Button>
            ))}
            <Button size="xs" variant="ghost" onClick={() => openLogs(members)}>
              {t('sets.aggregateLogs')}
            </Button>
          </div>
        </div>
      ))}
      <div className="flex items-center justify-between">
        <strong>{t('sets.selectServices', { count: ids.length })}</strong>
        <Button size="xs" disabled={!running.length} onClick={() => change(running)}>
          {t('sets.selectRunning', { count: running.length })}
        </Button>
      </div>
      <ServiceList services={services} ids={ids} change={change} />
      <input
        value={name}
        onChange={(e) => setName(e.target.value)}
        placeholder={t('sets.namePlaceholder')}
        className={inputClass}
      />
      <p className="text-xs leading-5 text-[var(--ds-fg-3)]">{t('sets.hint')}</p>
      <div className="flex gap-2">
        <Button
          variant="primary"
          disabled={!label || !ids.length}
          onClick={() => save({ ...flow, sets: { ...flow.sets, [label]: ids } })}
        >
          {Object.hasOwn(flow.sets, label) ? t('sets.updateExisting') : t('sets.saveSet')}
        </Button>
        <Button disabled={!ids.length} onClick={() => openLogs(ids)}>
          {t('sets.viewAggregateLogs')}
        </Button>
      </div>
    </>
  );
}

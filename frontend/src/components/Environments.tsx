import React from 'react';
import { Button, ConfirmDeleteButton, inputClass, selectClass } from './UiPrimitives';
import { parseVars } from '../utils/workflows';
import { useI18n } from '../i18n';

import type { SectionProps } from './Workflows';
export function Environments({ flow, save, toast }: SectionProps) {
  const { t } = useI18n();
  const [name, setName] = React.useState('');
  const [raw, setRaw] = React.useState('');
  function edit(key: string) {
    setName(key);
    setRaw(
      Object.entries(flow.environments[key])
        .map(([k, v]) => k + '=' + v)
        .join('\n'),
    );
  }
  function submit() {
    const key = name.trim();
    try {
      void save({
        ...flow,
        active: key,
        environments: { ...flow.environments, [key]: parseVars(raw) },
      });
    } catch (e) {
      toast((e as Error).message, 'error');
    }
  }
  return (
    <>
      <label className="block">{t('envs.currentLabel')}</label>
      <select
        className={selectClass}
        aria-label={t('envs.currentLabel')}
        value={flow.active}
        onChange={(e) => save({ ...flow, active: e.target.value })}
      >
        <option value="">{t('envs.useServiceDefault')}</option>
        {Object.keys(flow.environments).map((k) => (
          <option key={k} value={k}>
            {k}
          </option>
        ))}
      </select>
      {Object.keys(flow.environments).map((k) => (
        <div className="flex items-center gap-2" key={k}>
          <span className="flex-1 truncate">{k}</span>
          <Button size="xs" onClick={() => edit(k)}>
            {t('common.edit')}
          </Button>
          <ConfirmDeleteButton
            label={t('common.delete')}
            onConfirm={() => {
              const environments = { ...flow.environments };
              delete environments[k];
              void save({ ...flow, environments, active: k === flow.active ? '' : flow.active });
            }}
          />
        </div>
      ))}
      <input
        className={inputClass}
        value={name}
        placeholder={t('envs.namePlaceholder')}
        onChange={(e) => setName(e.target.value)}
      />
      <textarea
        className={inputClass + ' min-h-36 py-2 font-mono-code'}
        value={raw}
        placeholder="SPRING_PROFILES_ACTIVE=dev"
        onChange={(e) => setRaw(e.target.value)}
      />
      <p className="text-xs leading-5 text-[var(--ds-fg-3)]">{t('envs.hint')}</p>
      <Button variant="primary" disabled={!name.trim()} onClick={submit}>
        {t('envs.saveEnableBtn')}
      </Button>
    </>
  );
}

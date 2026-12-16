import { Plus, Trash2 } from 'lucide-react';
import { Button, inputClass } from '../../components/UiPrimitives';
import type { useServiceConfig } from './useServiceConfig';
import { useI18n } from '../../i18n';

export function EnvFields({
  envRows,
  secrets,
  addEnvRow,
  updateEnvRow,
  removeEnvRow,
}: ReturnType<typeof useServiceConfig>) {
  const { t } = useI18n();
  return (
    <div className="rounded-xl bg-[var(--ds-surface)]/55 p-5 ring-1 ring-inset ring-[var(--ds-hairline)] space-y-3.5">
      <div className="flex items-center justify-between gap-2">
        <div>
          <h3 className="text-sm font-semibold text-[var(--ds-fg)]">{t('config.envSection')}</h3>
          <p className="mt-0.5 text-xs text-[var(--ds-fg-3)]">
            {t('config.envHintPre')}
            <code className="rounded-sm bg-[var(--ds-canvas)] px-1.5 py-0.5 font-mono-code text-2xs">
              {'{{secret:KEY}}'}
            </code>
            {t('config.envHintMid')}
            {secrets.length > 0
              ? t('config.envAvailable', {
                  list: secrets
                    .slice(0, 3)
                    .map((s) => s.key)
                    .join(', '),
                  more: secrets.length > 3 ? '...' : '',
                })
              : ''}
          </p>
        </div>
        <Button type="button" size="xs" variant="secondary" onClick={addEnvRow}>
          <Plus className="h-3.5 w-3.5" />
          {t('config.addEnvVar')}
        </Button>
      </div>

      {envRows.length === 0 ? (
        <div className="rounded-md bg-[var(--ds-canvas)]/60 px-4 py-3 text-xs text-[var(--ds-fg-3)]">
          {t('config.envEmpty')}
        </div>
      ) : (
        <div className="space-y-2">
          {envRows.map((row) => (
            <div key={row.id} className="grid grid-cols-[1fr_1.4fr_auto] items-center gap-2">
              <input
                value={row.key}
                onChange={(e) => updateEnvRow(row.id, 'key', e.target.value)}
                placeholder="KEY"
                className={`${inputClass} font-mono-code`}
              />
              <input
                value={row.value}
                onChange={(e) => updateEnvRow(row.id, 'value', e.target.value)}
                placeholder={t('config.envValuePlaceholder')}
                className={`${inputClass} font-mono-code`}
              />
              <button
                type="button"
                onClick={() => removeEnvRow(row.id)}
                aria-label={t('config.deleteEnvAria')}
                className="flex h-8 w-8 items-center justify-center rounded-sm text-[var(--ds-fg-3)] [@media(hover:hover)]:hover:bg-[var(--ds-danger-soft)] [@media(hover:hover)]:hover:text-[var(--ds-danger-text)] cursor-pointer"
              >
                <Trash2 className="h-3.5 w-3.5" />
              </button>
            </div>
          ))}
        </div>
      )}
    </div>
  );
}

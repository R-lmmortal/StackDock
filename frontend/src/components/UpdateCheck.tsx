import React from 'react';
import { api, openExternalUrl, type Update } from '../api';
import { useI18n } from '../i18n';
import { Button } from './UiPrimitives';

export function UpdateCheck({ current }: { current: string }) {
  const { t } = useI18n();
  const [result, setResult] = React.useState<Update>();
  const [loading, setLoading] = React.useState(false);
  const [error, setError] = React.useState('');
  async function check() {
    setLoading(true);
    setError('');
    setResult(undefined);
    try {
      setResult(await api.checkUpdate());
    } catch (err) {
      setError(err instanceof Error ? err.message : String(err));
    } finally {
      setLoading(false);
    }
  }
  return (
    <section className="space-y-2.5">
      <h2 className="px-1 text-xs font-semibold text-[var(--ds-fg-2)]">{t('update.title')}</h2>
      <div className="space-y-3 rounded-xl bg-[var(--ds-surface)]/55 px-5 py-3.5 shadow-[var(--ds-card-shadow)] ring-1 ring-inset ring-[var(--ds-hairline)]">
        <div className="flex items-center justify-between gap-3">
          <div>
            <div className="text-sm font-medium">StackDock v{current}</div>
            <p className="mt-0.5 text-xs text-[var(--ds-fg-3)]">{t('update.hint')}</p>
          </div>
          <Button disabled={loading} onClick={check}>{t(loading ? 'update.checking' : 'update.check')}</Button>
        </div>
        {error && <p role="alert" className="text-xs text-[var(--ds-danger-text)]">{error}</p>}
        {result && (
          <div role="status" className="space-y-2 text-xs">
            <div className="flex items-center justify-between gap-2">
              <span className="font-medium text-[var(--ds-ok-text)]">
                {t(result.available ? 'update.new' : 'update.current', { version: result.version })}
              </span>
              <Button size="xs" onClick={() => openExternalUrl(result.url).catch((e) => setError(String(e)))}>
                {t('update.open')}
              </Button>
            </div>
            {result.notes && (
              <details open={result.available}>
                <summary className="cursor-pointer">{t('update.notes')}</summary>
                <p className="mt-2 max-h-44 overflow-auto leading-relaxed whitespace-pre-wrap break-words text-[var(--ds-fg-2)]">{result.notes}</p>
              </details>
            )}
          </div>
        )}
      </div>
    </section>
  );
}

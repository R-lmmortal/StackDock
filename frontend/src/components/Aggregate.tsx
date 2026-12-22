import React from 'react';
import type { Service, LogEntry } from '../api';
import { Button, inputClass, selectClass } from './UiPrimitives';
import { aggregateLogs } from '../utils/workflows';
import { LogViewport, logKey } from './LogViewport';
import { stripAnsiCodes } from '../utils/ansi';
import { useI18n } from '../i18n';

type FilterMode = 'all' | 'error' | 'warn' | 'bookmarks';

export function Aggregate({
  services,
  logs,
  wordWrap,
  close,
  limit,
}: {
  services: Service[];
  logs: Record<string, LogEntry[]>;
  wordWrap: boolean;
  close: () => void;
  limit: number;
}) {
  const { t } = useI18n();
  const [term, search] = React.useState('');
  const [source, choose] = React.useState('');
  const [mode, change] = React.useState<FilterMode>('all');
  const [follow, stick] = React.useState(true);
  const [marks, mark] = React.useState<Map<string, LogEntry>>(new Map());
  const keys = React.useMemo(() => new Set(marks.keys()), [marks]);
  const toggle = React.useCallback(
    (entry: LogEntry) =>
      mark((old) => {
        const next = new Map(old);
        if (!next.delete(logKey(entry))) next.set(logKey(entry), entry);
        return next;
      }),
    [],
  );
  const rows = React.useMemo(() => {
    const subset = services.filter((s) => !source || s.id === source);
    const query = term.trim().toLowerCase();
    const contains = (text: string) => stripAnsiCodes(text).toLowerCase().includes(query);
    if (mode === 'bookmarks') {
      return [...marks.values()].filter(
        (l) => subset.some((s) => s.id === l.sourceId) && (!query || contains(l.text)),
      );
    }
    const level = mode === 'error' ? 'error' : mode === 'warn' ? 'warn' : null;
    if (!level && !query) return aggregateLogs(subset, logs, limit);
    return aggregateLogs(subset, logs, {
      limit,
      match: (line, name) =>
        (!level || line.level === level) && (!query || contains(`[${name}] ${line.text}`)),
    });
  }, [mode, marks, services, source, logs, limit, term]);
  return (
    <div className="flex h-full min-h-0 flex-col">
      <div className="flex flex-wrap items-center gap-2 border-b border-[var(--ds-hairline)] p-3">
        <Button size="sm" onClick={close}>
          {t('aggregate.back')}
        </Button>
        <strong className="text-sm">{t('aggregate.title', { count: rows.length })}</strong>
        <select
          className={selectClass + ' max-w-44'}
          aria-label={t('aggregate.sourceAria')}
          value={source}
          onChange={(e) => choose(e.target.value)}
        >
          <option value="">{t('aggregate.allServices', { count: services.length })}</option>
          {services.map((s) => (
            <option key={s.id} value={s.id}>
              {s.name}
            </option>
          ))}
        </select>
        <select
          className={selectClass + ' max-w-28'}
          aria-label={t('aggregate.levelAria')}
          value={mode}
          onChange={(e) => change(e.target.value as FilterMode)}
        >
          <option value="all">{t('common.all')}</option>
          <option value="error">{t('common.error')}</option>
          <option value="warn">{t('common.warn')}</option>
          <option value="bookmarks">{t('aggregate.modeBookmarks')}</option>
        </select>
        <input
          className={inputClass + ' min-w-36 flex-1'}
          placeholder={t('aggregate.searchPlaceholder')}
          value={term}
          onChange={(e) => search(e.target.value)}
        />
      </div>
      <div className="flex min-h-0 flex-1 flex-col bg-[var(--ds-term-bg)]">
        {!rows.length ? (
          <p className="p-6 text-sm text-[var(--ds-term-fg)]">{t('aggregate.waiting')}</p>
        ) : (
          <LogViewport
            logs={rows}
            wordWrap={wordWrap}
            stickBottom={follow}
            onStickBottomChange={stick}
            searchQuery={term}
            bookmarks={keys}
            onBookmark={toggle}
          />
        )}
      </div>
      <div className="flex items-center justify-between px-3 py-2 text-xs text-[var(--ds-fg-3)]">
        <span>
          {mode === 'bookmarks'
            ? t('aggregate.tempBookmarks')
            : t('aggregate.recentMatched', { limit })}
          {t('aggregate.bookmarkClearNote')}
        </span>
        <Button size="xs" variant="ghost" onClick={() => stick(!follow)}>
          {follow ? t('logs.pauseFollow') : t('aggregate.followLatest')}
        </Button>
      </div>
    </div>
  );
}

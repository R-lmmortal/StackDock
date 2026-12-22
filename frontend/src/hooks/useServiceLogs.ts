import React from 'react';
import { api, isTauriRuntime, subscribeServiceLogsBatch, type LogEntry } from '../api';
import { computeWatchCursor, mergeLogsWithCap } from '../utils/logs';
import { t } from '../i18n';

type Cache = Record<string, LogEntry[]>;

export function useServiceLogs(
  ids: string[],
  limit: number,
  onError: (msg: string, tone: 'error') => void,
) {
  const [logs, setLogs] = React.useState<Cache>({});
  const [evicted, setEvicted] = React.useState<Record<string, boolean>>({});
  const [visible, setVisible] = React.useState(!document.hidden);
  const floor = React.useRef(new Map<string, number>());
  const current = React.useRef<Cache>({});
  const selection = JSON.stringify(ids);

  React.useEffect(() => {
    const update = () => setVisible(!document.hidden);
    document.addEventListener('visibilitychange', update);
    return () => document.removeEventListener('visibilitychange', update);
  }, []);

  React.useEffect(() => {
    const watched = new Set<string>(JSON.parse(selection));
    const cache = Object.fromEntries(
      Object.entries(current.current)
        .filter(([id]) => watched.has(id))
        .map(([id, lines]) => [id, lines.slice(-limit)]),
    );
    current.current = cache;
    setLogs(cache);
    for (const id of floor.current.keys()) if (!watched.has(id)) floor.current.delete(id);
    let cancelled = false;
    function receive(id: string, lines: LogEntry[], first = 1) {
      if (cancelled || !watched.has(id)) return;
      const dropped = Math.max(floor.current.get(id) ?? 0, first - 1);
      floor.current.set(id, dropped);
      const next = mergeLogsWithCap(current.current[id] ?? [], lines, limit, dropped);
      current.current = { ...current.current, [id]: next };
      setLogs(current.current);
    }
    const listening = subscribeServiceLogsBatch((batch) => {
      receive(batch.service_id, batch.entries, batch.first_seq);
      const dropped = Boolean(batch.evicted);
      setEvicted((prev) =>
        Boolean(prev[batch.service_id]) === dropped
          ? prev
          : { ...prev, [batch.service_id]: dropped },
      );
    });
    listening
      .then(async () => {
        if (cancelled) return;
        const active = visible ? [...watched] : [];
        if (isTauriRuntime()) {
          await api.watchLogs(
            Object.fromEntries(
              active.map((id) => [
                id,
                computeWatchCursor(current.current[id], floor.current.get(id) ?? 0),
              ]),
            ),
          );
        } else {
          for (const id of active) receive(id, await api.getServiceLogs(id, limit));
        }
      })
      .catch(() => {
        if (!cancelled) onError(t('logs.subscribeFailed'), 'error');
      });
    return () => {
      cancelled = true;
      void listening.then((unlisten) => unlisten());
    };
  }, [selection, visible, limit, onError]);

  async function clear(id: string) {
    try {
      const through = (await api.clearServiceLogs(id)) ?? current.current[id]?.at(-1)?.seq ?? 0;
      const nextFloor = Math.max(through, floor.current.get(id) ?? 0);
      floor.current.set(id, nextFloor);
      current.current = {
        ...current.current,
        [id]: (current.current[id] ?? []).filter((e) => e.seq > nextFloor),
      };
      setLogs(current.current);
      setEvicted((prev) => ({ ...prev, [id]: false }));
    } catch (e) {
      onError(e instanceof Error ? e.message : t('logs.clearFailed'), 'error');
    }
  }
  return { logsByService: logs, evictedLogs: evicted, handleClearServiceLogs: clear };
}

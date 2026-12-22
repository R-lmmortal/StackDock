import React from 'react';
import {
  AlertTriangle,
  ExternalLink,
  Radio,
  RefreshCw,
  Search,
  ShieldAlert,
  Square,
  Terminal,
  X,
} from 'lucide-react';
import { api, openExternalUrl, type PortEntry } from '../api';
import {
  Button,
  ConfirmDeleteButton,
  SegmentedControl,
  StatusDot,
  Tag,
} from '../components/UiPrimitives';
import { formatLocaleClock, useI18n } from '../i18n';
import { IS_MAC } from '../utils/platform';

const COMMON_DEV_PORTS = new Set([80, 443, 3306, 5432, 6379, 27017, 15672]);

function isDevOrRelevantPort(entry: PortEntry): boolean {
  if (entry.managed_service_id || entry.expected_by_services.length > 0) return true;
  if (entry.port >= 3000 && entry.port <= 9999) return true;
  if (COMMON_DEV_PORTS.has(entry.port)) return true;
  const pname = entry.process_name.toLowerCase();
  return (
    pname.includes('node') ||
    pname.includes('java') ||
    pname.includes('bun') ||
    pname.includes('deno') ||
    pname.includes('python') ||
    pname === 'go' ||
    pname === 'go.exe' ||
    pname.includes('vite') ||
    pname.includes('nginx')
  );
}

function isConflict(entry: PortEntry): boolean {
  return !entry.managed_service_id && entry.expected_by_services.length > 0;
}

function isProtectedPid(entry: PortEntry): boolean {
  if (entry.is_self || entry.pid === 0) return true;
  return IS_MAC ? entry.pid === 1 : entry.pid === 4;
}

export function PortsPage({
  onSelectServiceAndGoDock,
  onToast,
}: {
  onSelectServiceAndGoDock: (serviceId: string) => void;
  onToast: (msg: string, tone?: 'ok' | 'error') => void;
}) {
  const { t } = useI18n();
  const [entries, setEntries] = React.useState<PortEntry[]>([]);
  const [loading, setLoading] = React.useState(false);
  const [filterMode, setFilterMode] = React.useState<'dev' | 'conflict' | 'all'>('dev');
  const [query, setQuery] = React.useState('');
  const [lastScannedAt, setLastScannedAt] = React.useState<string>('');
  const [killingPid, setKillingPid] = React.useState<number | null>(null);
  const reqSeqRef = React.useRef(0);
  const mountedRef = React.useRef(true);
  const rescanTimerRef = React.useRef<number | null>(null);

  React.useEffect(() => {
    mountedRef.current = true;
    return () => {
      mountedRef.current = false;
      if (rescanTimerRef.current !== null) {
        window.clearTimeout(rescanTimerRef.current);
        rescanTimerRef.current = null;
      }
    };
  }, []);

  const runScan = React.useCallback(async () => {
    const seq = ++reqSeqRef.current;
    setLoading(true);
    try {
      const list = await api.scanListeningPorts();
      if (!mountedRef.current || seq !== reqSeqRef.current) return;
      setEntries(list);
      setLastScannedAt(formatLocaleClock(new Date()));
    } catch (err) {
      if (!mountedRef.current || seq !== reqSeqRef.current) return;
      onToast(err instanceof Error ? err.message : t('ports.scanFailed'), 'error');
    } finally {
      if (mountedRef.current && seq === reqSeqRef.current) {
        setLoading(false);
      }
    }
  }, [onToast, t]);

  React.useEffect(() => {
    runScan();
  }, [runScan]);

  const counts = React.useMemo(() => {
    let dev = 0;
    let conflict = 0;
    let managed = 0;
    for (const e of entries) {
      if (isDevOrRelevantPort(e)) dev += 1;
      if (isConflict(e)) conflict += 1;
      if (e.managed_service_id) managed += 1;
    }
    return { all: entries.length, dev, conflict, managed };
  }, [entries]);

  const filtered = React.useMemo(() => {
    const q = query.trim().toLowerCase();
    return entries.filter((e) => {
      if (filterMode === 'dev' && !isDevOrRelevantPort(e)) return false;
      if (filterMode === 'conflict' && !isConflict(e)) return false;
      if (!q) return true;
      return (
        String(e.port).includes(q) ||
        String(e.pid).includes(q) ||
        e.process_name.toLowerCase().includes(q) ||
        e.executable_path.toLowerCase().includes(q) ||
        (e.managed_service_name?.toLowerCase().includes(q) ?? false) ||
        e.expected_by_services.some((s) => s.toLowerCase().includes(q))
      );
    });
  }, [entries, filterMode, query]);

  async function handleKill(entry: PortEntry) {
    setKillingPid(entry.pid);
    try {
      await api.killPortProcess(entry.pid);
      if (!mountedRef.current) return;
      onToast(
        entry.managed_service_name
          ? t('ports.stoppedManaged', { name: entry.managed_service_name, port: entry.port })
          : t('ports.killedProcess', {
              name: entry.process_name,
              pid: entry.pid,
              port: entry.port,
            }),
      );
      if (rescanTimerRef.current !== null) window.clearTimeout(rescanTimerRef.current);
      rescanTimerRef.current = window.setTimeout(() => {
        rescanTimerRef.current = null;
        if (mountedRef.current) void runScan();
      }, 280);
    } catch (err) {
      if (mountedRef.current) {
        onToast(err instanceof Error ? err.message : t('ports.killFailed'), 'error');
      }
    } finally {
      if (mountedRef.current) {
        setKillingPid(null);
      }
    }
  }

  return (
    <div className="flex h-full min-h-0 flex-col">
      {/* Conflict alert banner if any expected port is blocked */}
      {counts.conflict > 0 && (
        <div className="mx-5 mt-4 flex flex-wrap items-center justify-between gap-3 rounded-lg bg-[var(--ds-danger-soft)] px-4 py-3 text-sm text-[var(--ds-danger-text)]">
          <div className="flex items-center gap-2.5 font-medium">
            <AlertTriangle className="h-4 w-4 shrink-0" />
            <span>{t('ports.conflictBanner', { count: counts.conflict })}</span>
          </div>
          {filterMode !== 'conflict' && (
            <Button size="xs" variant="danger" onClick={() => setFilterMode('conflict')}>
              {t('ports.onlyConflicts')}
            </Button>
          )}
        </div>
      )}

      {/* Calm unified toolbar */}
      <div className="flex flex-wrap items-center justify-between gap-3 px-5 py-4">
        <div className="flex flex-wrap items-center gap-3">
          <SegmentedControl
            value={filterMode}
            onChange={setFilterMode}
            options={[
              { value: 'dev', label: t('ports.filterDev'), count: counts.dev },
              {
                value: 'conflict',
                label: t('ports.filterConflict'),
                count: counts.conflict,
                tone: 'danger',
              },
              { value: 'all', label: t('ports.filterAll'), count: counts.all },
            ]}
          />
          {lastScannedAt && (
            <span className="hidden tabular-nums font-mono-code text-2xs text-[var(--ds-fg-3)] md:inline">
              {t('ports.scannedAt', { time: lastScannedAt, managed: counts.managed })}
            </span>
          )}
        </div>

        <div className="flex items-center gap-2">
          <div className="relative flex items-center">
            <Search className="pointer-events-none absolute left-2.5 h-3.5 w-3.5 text-[var(--ds-fg-3)]" />
            <input
              value={query}
              onChange={(e) => setQuery(e.target.value)}
              placeholder={t('ports.searchPlaceholder')}
              aria-label={t('ports.searchAria')}
              className="h-8 w-44 rounded-md bg-[var(--ds-surface)] pl-8 pr-7 text-xs text-[var(--ds-fg)] placeholder:text-[var(--ds-fg-3)] ring-1 ring-inset ring-[var(--ds-hairline)] focus:ring-2 focus:ring-[var(--ds-accent)]/40 focus:outline-none sm:w-56"
            />
            {query && (
              <button
                type="button"
                onClick={() => setQuery('')}
                aria-label={t('common.clearSearch')}
                className="absolute right-2 text-[var(--ds-fg-3)] hover:text-[var(--ds-fg)] cursor-pointer"
              >
                <X className="h-3 w-3" />
              </button>
            )}
          </div>

          <Button size="sm" variant="secondary" disabled={loading} onClick={runScan}>
            <RefreshCw className={`h-3.5 w-3.5 ${loading ? 'animate-spin' : ''}`} />
            {loading ? t('ports.scanning') : t('ports.rescan')}
          </Button>
        </div>
      </div>

      {/* Ports Table */}
      <div className="flex-1 overflow-auto border-t border-[var(--ds-hairline)]">
        {filtered.length === 0 ? (
          <div className="flex flex-col items-center justify-center px-6 py-16 text-center">
            <span className="flex h-10 w-10 items-center justify-center rounded-lg bg-[var(--ds-surface)] text-[var(--ds-fg-3)]">
              <Radio className="h-5 w-5" />
            </span>
            <p className="mt-3 text-sm font-semibold text-[var(--ds-fg)]">
              {filterMode === 'conflict' ? t('ports.emptyConflictTitle') : t('ports.emptyTitle')}
            </p>
            <p className="mt-1 text-xs text-[var(--ds-fg-3)]">
              {filterMode === 'dev' ? t('ports.emptyDevHint') : t('ports.emptyOtherHint')}
            </p>
          </div>
        ) : (
          <table className="w-full min-w-[680px] border-collapse text-left text-sm">
            <thead className="mac-glass sticky top-0 z-10">
              <tr className="border-b border-[var(--ds-hairline)] text-2xs font-medium text-[var(--ds-fg-3)]">
                <th className="py-2.5 pl-6 pr-3 font-medium">{t('ports.colPort')}</th>
                <th className="px-3 py-2.5 font-medium">{t('ports.colAddr')}</th>
                <th className="px-3 py-2.5 font-medium">{t('ports.colPid')}</th>
                <th className="px-3 py-2.5 font-medium">{t('ports.colProcess')}</th>
                <th className="px-3 py-2.5 font-medium">{t('ports.colOwnership')}</th>
                <th className="py-2.5 pl-3 pr-6 text-right font-medium">{t('ports.colActions')}</th>
              </tr>
            </thead>
            <tbody className="divide-y divide-[var(--ds-hairline)]">
              {filtered.map((entry) => {
                const conflict = isConflict(entry);
                const protectedProc = isProtectedPid(entry);
                const canOpenHttp =
                  entry.port >= 80 &&
                  entry.port <= 65535 &&
                  entry.port !== 3306 &&
                  entry.port !== 5432 &&
                  entry.port !== 6379;
                return (
                  <tr
                    key={`${entry.port}-${entry.pid}-${entry.local_addr}`}
                    className={`transition-colors duration-100 ${
                      conflict
                        ? 'bg-[var(--ds-danger-soft)]/45 [@media(hover:hover)]:hover:bg-[var(--ds-danger-soft)]/80'
                        : '[@media(hover:hover)]:hover:bg-[var(--ds-hover)]'
                    }`}
                  >
                    <td className="py-3 pl-6 pr-3">
                      <div className="flex items-center gap-2">
                        <StatusDot
                          tone={conflict ? 'danger' : entry.managed_service_id ? 'ok' : 'muted'}
                        />
                        <span className="tabular-nums font-mono-code text-sm font-semibold text-[var(--ds-fg)]">
                          :{entry.port}
                        </span>
                        {canOpenHttp && (
                          <button
                            type="button"
                            onClick={() => openExternalUrl(`http://localhost:${entry.port}`)}
                            title={t('ports.openInBrowser', { url: `http://localhost:${entry.port}` })}
                            className="rounded-sm p-1 text-[var(--ds-fg-3)] [@media(hover:hover)]:hover:bg-[var(--ds-surface)] [@media(hover:hover)]:hover:text-[var(--ds-fg)] cursor-pointer"
                          >
                            <ExternalLink className="h-3 w-3" />
                          </button>
                        )}
                      </div>
                    </td>
                    <td className="px-3 py-3 font-mono-code text-xs text-[var(--ds-fg-3)]">
                      {entry.local_addr}
                    </td>
                    <td className="px-3 py-3 tabular-nums font-mono-code text-xs text-[var(--ds-fg-2)] selectable">
                      {entry.pid}
                    </td>
                    <td className="max-w-[280px] px-3 py-3">
                      <div className="truncate font-mono-code text-sm font-medium text-[var(--ds-fg)]">
                        {entry.process_name}
                      </div>
                      {entry.executable_path && (
                        <div
                          title={entry.executable_path}
                          className="mt-0.5 truncate font-mono-code text-2xs text-[var(--ds-fg-3)] selectable"
                        >
                          {entry.executable_path}
                        </div>
                      )}
                    </td>
                    <td className="px-3 py-3">
                      <div className="flex flex-wrap items-center gap-1.5">
                        {conflict && (
                          <Tag tone="danger">
                            <ShieldAlert className="h-3 w-3" />
                            {t('ports.blocking', { services: entry.expected_by_services.join(', ') })}
                          </Tag>
                        )}
                        {entry.managed_service_id && entry.managed_service_name && (
                          <button
                            type="button"
                            onClick={() => onSelectServiceAndGoDock(entry.managed_service_id!)}
                            className="inline-flex items-center gap-1 rounded-sm bg-[var(--ds-ok-soft)] px-2 py-[2px] text-2xs font-medium text-[var(--ds-ok-text)] [@media(hover:hover)]:hover:opacity-85 cursor-pointer"
                          >
                            <Terminal className="h-3 w-3" />
                            {t('ports.managedTag', { name: entry.managed_service_name })}
                          </button>
                        )}
                        {entry.is_self && <Tag tone="neutral">StackDock</Tag>}
                        {!conflict && !entry.managed_service_id && !entry.is_self && (
                          <span className="text-xs text-[var(--ds-fg-3)]">
                            {t('ports.externalProcess')}
                          </span>
                        )}
                      </div>
                    </td>
                    <td className="py-2.5 pl-3 pr-6 text-right">
                      {protectedProc ? (
                        <span className="text-xs text-[var(--ds-fg-3)]">{t('ports.protected')}</span>
                      ) : entry.managed_service_id ? (
                        <Button
                          size="xs"
                          variant="stop"
                          disabled={killingPid === entry.pid}
                          onClick={() => handleKill(entry)}
                        >
                          <Square className="h-2.5 w-2.5 fill-current" />
                          {t('ports.stopService')}
                        </Button>
                      ) : (
                        <ConfirmDeleteButton
                          size="xs"
                          quiet={!conflict}
                          label={killingPid === entry.pid ? t('ports.killing') : t('ports.killProcess')}
                          confirmLabel={t('ports.confirmKillPid', { pid: entry.pid })}
                          onConfirm={() => handleKill(entry)}
                        />
                      )}
                    </td>
                  </tr>
                );
              })}
            </tbody>
          </table>
        )}
      </div>
    </div>
  );
}

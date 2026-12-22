/** Quick search over services and launch sets, with start, stop and restart from the keyboard. */
import React from 'react';
import { Layers, LoaderCircle, Search } from 'lucide-react';
import { api, type Project, type Service, type ServiceRuntimeSnapshot } from '../api';
import { useI18n } from '../i18n';
import { statusLabel } from '../pages/dock/labels';
import { isUp } from '../utils/launch';
import { MOD_KEY } from '../utils/platform';
import { searchServices, searchSets, type LaunchSet } from '../utils/workflows';
import { Kbd, ServiceIconBadge } from './UiPrimitives';

type Hit =
  { kind: 'service'; key: string; service: Service } | { kind: 'set'; key: string; set: LaunchSet };

export function ServiceSearch({
  projects,
  services,
  snapshots,
  jump,
  openSet,
  toast,
  close,
}: {
  projects: Project[];
  services: Service[];
  snapshots: Record<string, ServiceRuntimeSnapshot>;
  jump: (serviceId: string) => void;
  openSet: (projectId: string) => void;
  toast: (msg: string, tone?: 'error' | 'ok') => void;
  close: () => void;
}) {
  const { t } = useI18n();
  const [query, setQuery] = React.useState('');
  const [index, setIndex] = React.useState(0);
  const [sets, setSets] = React.useState<LaunchSet[]>([]);
  const [busy, setBusy] = React.useState<string | null>(null);
  const labels = Object.fromEntries(projects.map((p) => [p.id, p.name]));
  const hits: Hit[] = [
    ...searchServices(services, query, labels).map((service): Hit => ({
      kind: 'service',
      key: service.id,
      service,
    })),
    ...searchSets(sets, query, labels, t('search.setLabel')).map((set): Hit => ({
      kind: 'set',
      key: `${set.project}/${set.name}`,
      set,
    })),
  ];

  const projectIds = projects.map((p) => p.id).join();
  React.useEffect(() => {
    let live = true;
    const ids = projectIds ? projectIds.split(',') : [];
    Promise.all(ids.map(async (project) => ({ project, flow: await api.getWorkflow(project) })))
      .then((flows) => {
        if (!live) return;
        setSets(
          flows.flatMap(({ project, flow }) =>
            Object.entries(flow.sets).map(([name, ids]) => ({ project, name, ids })),
          ),
        );
      })
      .catch((err) => console.warn(err));
    return () => {
      live = false;
    };
  }, [projectIds]);

  React.useEffect(() => {
    document.getElementById('search-hit-' + index)?.scrollIntoView({ block: 'nearest' });
  }, [index]);

  React.useEffect(() => {
    const onKey = (e: KeyboardEvent) => {
      if (e.key === 'Escape') close();
    };
    window.addEventListener('keydown', onKey);
    return () => window.removeEventListener('keydown', onKey);
  }, [close]);

  function open(hit: Hit) {
    if (hit.kind === 'service') jump(hit.service.id);
    else openSet(hit.set.project);
  }

  /** The panel stays open, so the new state shows in place and more services can follow. */
  async function act(hit: Hit, restart: boolean) {
    if (busy) return;
    let run: () => Promise<unknown>;
    if (hit.kind === 'service') {
      const { id } = hit.service;
      if (snapshots[id]?.status === 'stopping') return;
      const up = isUp(snapshots[id]);
      run = () =>
        restart ? api.restartService(id) : up ? api.stopService(id) : api.startService(id);
    } else {
      const { project, name, ids } = hit.set;
      const up = ids.length > 0 && ids.every((id) => isUp(snapshots[id]));
      run = () => api.runSet(project, name, restart ? 'restart' : up ? 'stop' : 'start');
    }
    setBusy(hit.key);
    try {
      await run();
    } catch (err) {
      toast(err instanceof Error ? err.message : t('common.startFailed'), 'error');
    } finally {
      setBusy(null);
    }
  }

  function onKeyDown(e: React.KeyboardEvent) {
    // Enter also confirms text in an input method.
    if (e.nativeEvent.isComposing) return;
    if (e.key === 'ArrowDown' || e.key === 'ArrowUp') {
      e.preventDefault();
      const step = e.key === 'ArrowDown' ? 1 : -1;
      setIndex((i) => Math.max(0, Math.min(i + step, hits.length - 1)));
      return;
    }
    const hit = hits[index];
    if (e.key !== 'Enter' || e.repeat || !hit) return;
    e.preventDefault();
    if (e.ctrlKey || e.metaKey) void act(hit, false);
    else if (e.shiftKey) void act(hit, true);
    else open(hit);
  }

  return (
    <div
      className="fixed inset-0 z-50 flex items-start justify-center px-4 pt-[13vh]"
      role="dialog"
      aria-modal="true"
      aria-label={t('search.title')}
    >
      <div
        onClick={close}
        aria-hidden="true"
        className="fixed inset-0 bg-black/32 backdrop-blur-[3px]"
      />
      <div
        style={{ boxShadow: 'var(--ds-palette-shadow)' }}
        className="mac-glass animate-palette-in relative z-10 flex w-full max-w-[540px] flex-col overflow-hidden rounded-xl border border-[var(--ds-hairline-strong)]"
      >
        <div className="flex items-center gap-3 border-b border-[var(--ds-hairline)] px-4 py-3">
          <Search className="h-4 w-4 shrink-0 text-[var(--ds-fg-3)]" />
          <input
            className="min-w-0 flex-1 bg-transparent text-base text-[var(--ds-fg)] placeholder:text-[var(--ds-fg-3)] focus:outline-none"
            autoFocus
            role="combobox"
            aria-expanded
            aria-controls="search-hits"
            aria-activedescendant={hits[index] && 'search-hit-' + index}
            placeholder={t('search.placeholder')}
            aria-label={t('search.placeholder')}
            value={query}
            onChange={(e) => {
              setQuery(e.target.value);
              setIndex(0);
            }}
            onKeyDown={onKeyDown}
          />
          <Kbd>Esc</Kbd>
        </div>

        <div className="max-h-[360px] overflow-y-auto p-2">
          {!hits.length && (
            <p className="px-3 py-8 text-center text-sm text-[var(--ds-fg-3)]">
              {t('search.empty')}
            </p>
          )}
          <div id="search-hits" role="listbox" className="space-y-0.5">
            {hits.map((hit, i) => {
              const active = i === index;
              return (
                <button
                  key={hit.key}
                  id={'search-hit-' + i}
                  type="button"
                  role="option"
                  aria-selected={active}
                  tabIndex={-1}
                  onMouseMove={() => setIndex(i)}
                  onClick={() => open(hit)}
                  className={`flex w-full items-center gap-3 rounded-lg px-3 py-2.5 text-left transition-colors cursor-pointer ${
                    active
                      ? 'bg-[var(--ds-accent-soft)] ring-1 ring-inset ring-[var(--ds-accent)]/25'
                      : '[@media(hover:hover)]:hover:bg-[var(--ds-hover)]'
                  }`}
                >
                  {hit.kind === 'service' ? (
                    <ServiceHit
                      service={hit.service}
                      snap={snapshots[hit.service.id]}
                      project={labels[hit.service.project_id]}
                    />
                  ) : (
                    <SetHit
                      set={hit.set}
                      running={hit.set.ids.filter((id) => isUp(snapshots[id])).length}
                      project={labels[hit.set.project]}
                    />
                  )}
                  {busy === hit.key && (
                    <LoaderCircle className="h-3.5 w-3.5 shrink-0 animate-spin text-[var(--ds-fg-3)]" />
                  )}
                </button>
              );
            })}
          </div>
        </div>

        <div className="flex flex-wrap items-center gap-x-4 gap-y-1 border-t border-[var(--ds-hairline)] bg-[var(--ds-surface)]/45 px-4 py-2 text-2xs text-[var(--ds-fg-3)]">
          <Hint keys={['↵']}>{t('search.hintOpen')}</Hint>
          <Hint keys={[MOD_KEY, '↵']}>{t('search.hintToggle')}</Hint>
          <Hint keys={['Shift', '↵']}>{t('search.hintRestart')}</Hint>
        </div>
      </div>
    </div>
  );
}

function Hint({ keys, children }: { keys: string[]; children: React.ReactNode }) {
  return (
    <span className="flex items-center gap-1">
      {keys.map((key) => (
        <Kbd key={key}>{key}</Kbd>
      ))}
      <span className="ml-0.5">{children}</span>
    </span>
  );
}

function HitText({ title, detail }: { title: string; detail: string }) {
  return (
    <span className="min-w-0 flex-1">
      <strong className="block truncate text-sm font-medium text-[var(--ds-fg)]">{title}</strong>
      <span className="block truncate text-xs text-[var(--ds-fg-3)]">{detail}</span>
    </span>
  );
}

function ServiceHit({
  service,
  snap,
  project,
}: {
  service: Service;
  snap: ServiceRuntimeSnapshot | undefined;
  project: string;
}) {
  const status = snap?.status ?? 'stopped';
  const port = snap?.detected_ports?.[0] ?? service.expected_port;
  const tone =
    status === 'running'
      ? 'text-[var(--ds-ok-text)]'
      : status === 'crashed'
        ? 'text-[var(--ds-danger-text)]'
        : status === 'stopped'
          ? 'text-[var(--ds-fg-3)]'
          : 'text-[var(--ds-warn-text)]';
  return (
    <>
      <ServiceIconBadge kind={service.kind} status={status} size="sm" />
      <HitText
        title={service.name}
        detail={`${project} · ${service.module_name || service.kind}`}
      />
      <span className={`shrink-0 text-xs tabular-nums ${tone}`}>
        {statusLabel(status)}
        {port && <span className="ml-1.5 font-mono-code">:{port}</span>}
      </span>
    </>
  );
}

function SetHit({ set, running, project }: { set: LaunchSet; running: number; project: string }) {
  const { t } = useI18n();
  return (
    <>
      <span className="flex h-7 w-7 shrink-0 items-center justify-center rounded-md bg-[var(--ds-surface)] text-[var(--ds-fg-2)] ring-1 ring-inset ring-[var(--ds-hairline)]">
        <Layers className="h-3.5 w-3.5" />
      </span>
      <HitText title={set.name} detail={`${project} · ${t('search.setLabel')}`} />
      <span className="shrink-0 text-xs tabular-nums text-[var(--ds-fg-3)]">
        {t('search.setRunning', { running, total: set.ids.length })}
      </span>
    </>
  );
}

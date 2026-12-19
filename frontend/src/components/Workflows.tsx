import React from 'react';
import { CornerDownLeft, Search } from 'lucide-react';
import {
  api,
  type Project,
  type Service,
  type ServiceRuntimeSnapshot,
  type Workflow,
} from '../api';
import { Button, Kbd, selectClass, ServiceIconBadge, SlideDrawer } from './UiPrimitives';
import { searchServices } from '../utils/workflows';
import { useI18n } from '../i18n';

import { Rules } from './WorkflowRules';
import { Environments } from './Environments';
import { Preflight } from './Preflight';
import { Sets } from './LaunchSets';
type Props = {
  projects: Project[];
  services: Service[];
  snapshots: Record<string, ServiceRuntimeSnapshot>;
  selected: string | null;
  close: () => void;
  openLogs: (ids: string[]) => void;
  jump: (id: string) => void;
  toast: (msg: string, tone?: 'error' | 'ok') => void;
};

export function ServiceSearch(props: Props) {
  const { t } = useI18n();
  const [query, setQuery] = React.useState('');
  const [index, setIndex] = React.useState(0);
  const labels = Object.fromEntries(props.projects.map((p) => [p.id, p.name]));
  const matches = searchServices(props.services, query, labels);

  React.useEffect(() => {
    document.getElementById('search-hit-' + index)?.scrollIntoView({ block: 'nearest' });
  }, [index]);

  React.useEffect(() => {
    const onKey = (e: KeyboardEvent) => {
      if (e.key === 'Escape') props.close();
    };
    window.addEventListener('keydown', onKey);
    return () => window.removeEventListener('keydown', onKey);
  }, [props]);

  return (
    <div
      className="fixed inset-0 z-50 flex items-start justify-center px-4 pt-[13vh]"
      role="dialog"
      aria-modal="true"
      aria-label={t('search.title')}
    >
      <div
        onClick={props.close}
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
            placeholder={t('search.placeholder')}
            value={query}
            onChange={(e) => {
              setQuery(e.target.value);
              setIndex(0);
            }}
            onKeyDown={(e) => {
              if (e.key === 'Enter' && matches[index]) props.jump(matches[index].id);
              if (e.key === 'ArrowDown') {
                e.preventDefault();
                setIndex((i) => Math.min(i + 1, Math.max(0, matches.length - 1)));
              }
              if (e.key === 'ArrowUp') {
                e.preventDefault();
                setIndex((i) => Math.max(i - 1, 0));
              }
            }}
          />
          <Kbd>Esc</Kbd>
        </div>

        <div className="max-h-[360px] overflow-y-auto p-2">
          {!matches.length && (
            <p className="px-3 py-8 text-center text-sm text-[var(--ds-fg-3)]">
              {t('search.empty')}
            </p>
          )}
          <div className="space-y-0.5">
            {matches.map((s, i) => {
              const snap = props.snapshots[s.id];
              const status = snap?.status ?? 'stopped';
              const activePort = snap?.detected_ports?.[0] ?? s.expected_port;
              const active = i === index;
              return (
                <button
                  key={s.id}
                  id={'search-hit-' + i}
                  type="button"
                  onMouseEnter={() => setIndex(i)}
                  onClick={() => props.jump(s.id)}
                  className={`flex w-full items-center gap-3 rounded-lg px-3 py-2.5 text-left transition-colors cursor-pointer ${
                    active
                      ? 'bg-[var(--ds-accent-soft)] ring-1 ring-inset ring-[var(--ds-accent)]/25'
                      : '[@media(hover:hover)]:hover:bg-[var(--ds-hover)]'
                  }`}
                >
                  <ServiceIconBadge kind={s.kind} status={status} size="sm" />
                  <span className="min-w-0 flex-1">
                    <strong className="block truncate text-sm font-medium text-[var(--ds-fg)]">
                      {s.name}
                    </strong>
                    <span className="block truncate text-xs text-[var(--ds-fg-3)]">
                      {labels[s.project_id]} · {s.module_name || s.kind}
                    </span>
                  </span>
                  {activePort && (
                    <span
                      className={`shrink-0 font-mono-code text-xs tabular-nums ${
                        snap?.detected_ports?.[0]
                          ? 'font-medium text-[var(--ds-ok-text)]'
                          : 'text-[var(--ds-fg-3)]'
                      }`}
                    >
                      :{activePort}
                    </span>
                  )}
                  {active && (
                    <CornerDownLeft className="h-3.5 w-3.5 shrink-0 text-[var(--ds-accent-text)]" />
                  )}
                </button>
              );
            })}
          </div>
        </div>

        <div className="flex items-center justify-between border-t border-[var(--ds-hairline)] bg-[var(--ds-surface)]/45 px-4 py-2 text-2xs text-[var(--ds-fg-3)]">
          <span>{t('search.subtitle')}</span>
          <span className="flex items-center gap-1.5">
            <Kbd>↑↓</Kbd>
            <Kbd>↵</Kbd>
          </span>
        </div>
      </div>
    </div>
  );
}

export function WorkflowDrawer(props: Props) {
  const { t } = useI18n();
  const [project, setProject] = React.useState(
    props.services.find((s) => s.id === props.selected)?.project_id || props.projects[0]?.id,
  );
  return (
    <SlideDrawer
      open
      onClose={props.close}
      title={t('workflow.title')}
      subtitle={t('workflow.subtitle')}
      widthClass="max-w-[540px]"
    >
      <select
        className={selectClass}
        value={project}
        aria-label={t('workflow.projectAria')}
        onChange={(e) => setProject(e.target.value)}
      >
        {props.projects.map((p) => (
          <option key={p.id} value={p.id}>
            {p.name}
          </option>
        ))}
      </select>
      {project && (
        <Editor
          key={project}
          {...props}
          project={project}
          services={props.services.filter((s) => s.project_id === project)}
        />
      )}
    </SlideDrawer>
  );
}

type EditProps = Props & { project: string };
export type SectionProps = EditProps & { flow: Workflow; save: (data: Workflow) => Promise<void> };

type WorkflowTab = 'sets' | 'plan' | 'rules' | 'envs';

function Editor(props: EditProps) {
  const { t } = useI18n();
  const [flow, setFlow] = React.useState<Workflow>();
  const [busy, setBusy] = React.useState(false);
  const [tab, setTab] = React.useState<WorkflowTab>('sets');
  const { project, toast } = props;
  React.useEffect(() => {
    let live = true;
    api
      .getWorkflow(project)
      .then((data) => {
        if (live) setFlow(data);
      })
      .catch((e) => toast(e.message, 'error'));
    return () => {
      live = false;
    };
  }, [project, toast]);
  async function save(next: Workflow) {
    setBusy(true);
    try {
      await api.saveWorkflow(project, next);
      setFlow(next);
      toast(t('workflow.savedToast'));
    } catch (e) {
      toast((e as Error).message, 'error');
    } finally {
      setBusy(false);
    }
  }
  if (!flow) return <p className="mt-5 text-sm">{t('workflow.loading')}</p>;
  const section = { ...props, flow, save };
  const tabs: Array<{ id: WorkflowTab; label: string }> = [
    { id: 'sets', label: t('workflow.tabSets') },
    { id: 'plan', label: t('plan.tab') },
    { id: 'rules', label: t('workflow.tabRules') },
    { id: 'envs', label: t('workflow.tabEnvs') },
  ];
  return (
    <fieldset disabled={busy} className="mt-4 space-y-4 text-sm">
      <div className="flex flex-wrap gap-1 border-b border-[var(--ds-hairline)] pb-3">
        {tabs.map((item) => (
          <Button
            size="sm"
            key={item.id}
            variant={item.id === tab ? 'primary' : 'ghost'}
            onClick={() => setTab(item.id)}
          >
            {item.label}
          </Button>
        ))}
      </div>
      {tab === 'sets' ? (
        <Sets {...section} />
      ) : tab === 'plan' ? (
        <Preflight {...section} />
      ) : tab === 'envs' ? (
        <Environments {...section} />
      ) : (
        <Rules {...section} />
      )}
    </fieldset>
  );
}

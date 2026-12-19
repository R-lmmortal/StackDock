import React from 'react';
import {
  api,
  type Project,
  type Service,
  type ServiceRuntimeSnapshot,
  type Workflow,
} from '../api';
import { Button, inputClass, selectClass, SlideDrawer } from './UiPrimitives';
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
  return (
    <SlideDrawer
      open
      onClose={props.close}
      title={t('search.title')}
      subtitle={t('search.subtitle')}
    >
      <input
        className={inputClass}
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
      <div className="mt-3 space-y-1">
        {!matches.length && <p className="p-3 text-sm text-[var(--ds-fg-3)]">{t('search.empty')}</p>}
        {matches.map((s, i) => (
          <button
            key={s.id}
            id={'search-hit-' + i}
            onClick={() => props.jump(s.id)}
            className={
              'flex w-full items-center gap-3 rounded-md p-3 text-left hover:bg-[var(--ds-hover)] ' +
              (i === index ? 'bg-[var(--ds-hover)]' : '')
            }
          >
            <span className="min-w-0 flex-1">
              <strong className="block truncate text-sm">{s.name}</strong>
              <span className="block truncate text-xs text-[var(--ds-fg-3)]">
                {labels[s.project_id]} · {s.module_name || s.kind}
              </span>
            </span>
            <span className="font-mono-code text-xs">{s.expected_port}</span>
          </button>
        ))}
      </div>
    </SlideDrawer>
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

import React from 'react';
import {
  api,
  type Project,
  type Service,
  type ServiceRuntimeSnapshot,
  type Workflow,
} from '../api';
import { Button, selectClass, SlideDrawer } from './UiPrimitives';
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
  /** Opens on this project instead of the one of the selected service. */
  initialProject: string | null;
  close: () => void;
  openLogs: (ids: string[]) => void;
  jump: (id: string) => void;
  toast: (msg: string, tone?: 'error' | 'ok') => void;
};

export function WorkflowDrawer(props: Props) {
  const { t } = useI18n();
  const [project, setProject] = React.useState(
    props.initialProject ||
      props.services.find((s) => s.id === props.selected)?.project_id ||
      props.projects[0]?.id,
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

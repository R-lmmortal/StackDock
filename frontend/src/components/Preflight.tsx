import React from 'react';
import { ChevronRight, ListChecks, Play } from 'lucide-react';
import { api, type LaunchPlan } from '../api';
import { useI18n } from '../i18n';
import { Button, Tag, selectClass } from './UiPrimitives';
import type { SectionProps } from './Workflows';

export function Preflight(props: SectionProps) {
  const { t } = useI18n();
  const [scope, setScope] = React.useState('');
  if (!props.services.length) return <p>{t('rules.addServiceFirst')}</p>;
  return (
    <>
      <select className={selectClass} value={scope} aria-label={t('plan.scope')}
        onChange={(event) => setScope(event.target.value)}>
        <option value="">{t('plan.all')}</option>
        {Object.keys(props.flow.sets).map((name) => <option key={name} value={name}>{name}</option>)}
      </select>
      <Plan key={scope} {...props} scope={scope} />
    </>
  );
}

function Plan({ scope, project, services, snapshots, flow, jump, toast }: SectionProps & { scope: string }) {
  const { t } = useI18n();
  const [result, setResult] = React.useState<LaunchPlan>();
  const [checked, setChecked] = React.useState(false);
  const [pending, setPending] = React.useState<'loading' | 'checking' | 'starting' | null>('loading');
  const [error, setError] = React.useState('');
  const revision = React.useRef(0);
  const load = React.useCallback(async (check: boolean) => {
    const request = ++revision.current;
    setError('');
    setPending(check ? 'checking' : 'loading');
    try {
      const data = await api.getLaunchPlan(project, scope || null, check);
      if (request !== revision.current) return;
      setResult(data);
      setChecked(check);
    } catch (err) {
      if (request !== revision.current) return;
      setResult(undefined);
      setError(err instanceof Error ? err.message : String(err));
    } finally {
      if (request === revision.current) setPending(null);
    }
  }, [project, scope]);

  React.useEffect(() => {
    void load(false);
    return () => { revision.current++; };
  }, [load]);

  async function start() {
    setPending('starting');
    try {
      if (scope) await api.runSet(project, scope, 'start');
      else await api.startProject(project);
      toast(t('plan.submitted'));
    } catch (err) {
      toast(err instanceof Error ? err.message : String(err), 'error');
    } finally {
      setPending(null);
    }
  }

  const byId = new Map(services.map((service) => [service.id, service]));
  const entries = result?.tiers.flat() ?? [];
  const flagged = entries.filter((row) => row.issues.length > 0).length;
  const active = (id: string) => ['running', 'starting'].includes(snapshots[id]?.status);
  const remaining = entries.filter((row) => !active(row.id)).length;

  return (
    <div className="space-y-3">
      <div className="flex flex-wrap items-center gap-2">
        <Button size="sm" disabled={!!pending} onClick={() => load(true)}>
          <ListChecks className="size-4" />
          {t(pending === 'checking' ? 'plan.checking' : checked ? 'plan.recheck' : 'plan.check')}
        </Button>
        {result && (
          <Button className="ml-auto" size="sm" variant="primary" onClick={start}
            disabled={!!pending || !remaining}>
            <Play className="size-3.5" />
            {t('plan.start', { count: remaining })}
          </Button>
        )}
      </div>
      {pending === 'loading' && <p>{t('workflow.loading')}</p>}
      {error && <p role="alert" className="text-[var(--ds-danger-text)]">{error}</p>}
      {result && (
        <>
          <p className="text-xs leading-relaxed text-[var(--ds-fg-3)]">
            {t('plan.hint')}
          </p>
          <div role="status" className="flex flex-wrap items-center gap-2 text-xs">
            <strong>{t('plan.counts', { stages: result.tiers.length, count: entries.length })}</strong>
            {flow.active && <Tag tone="accent">{flow.active}</Tag>}
            {checked && !pending && (
              <Tag tone={flagged ? 'warn' : 'ok'}>
                {flagged ? t('plan.issues', { count: flagged }) : t('plan.passed')}
              </Tag>
            )}
          </div>
          {result.tiers.map((tier, index) => {
            const wait = result.ordered && index < result.tiers.length - 1;
            return (
              <section key={index} className="space-y-1.5">
                <div className="flex items-center justify-between gap-2 text-xs text-[var(--ds-fg-2)]">
                  <strong>{t('launch.tier', { tier: index + 1, total: result.tiers.length })}</strong>
                  {index < result.tiers.length - 1 && <span>{t(wait ? 'plan.wait' : 'plan.noWait')}</span>}
                </div>
                <div className="divide-y divide-[var(--ds-hairline)] rounded-lg border border-[var(--ds-hairline)]">
                  {tier.map(({ id, dependency, issues }) => {
                    const service = byId.get(id);
                    const probe = flow.probes?.[id];
                    const details = [
                      service?.expected_port ? 'TCP :' + service.expected_port : '',
                      wait && probe?.http_path && 'HTTP',
                      wait && probe?.log_pattern && t('plan.log'),
                      service?.auto_build_before_start && !active(id) && t('plan.build'),
                    ].filter(Boolean);
                    return (
                      <button type="button" key={id} onClick={() => jump(id)}
                        className="block w-full cursor-pointer px-3 py-2 text-left hover:bg-[var(--ds-hover)]">
                        <div className="flex items-center gap-2">
                          <span className="flex-1 truncate font-medium">{service?.name ?? id}</span>
                          {dependency && <Tag tone="accent">{t('plan.dependency')}</Tag>}
                          {active(id) && <Tag tone="ok">{t('plan.skip')}</Tag>}
                          <ChevronRight className="size-3.5 text-[var(--ds-fg-3)]" />
                        </div>
                        {!!details.length && <p className="mt-1 text-xs text-[var(--ds-fg-3)]">{details.join(' · ')}</p>}
                        {issues.map((issue, i) => (
                          <p key={i} className="mt-1 break-words text-xs text-[var(--ds-warn-text)]">{issue}</p>
                        ))}
                      </button>
                    );
                  })}
                </div>
              </section>
            );
          })}
        </>
      )}
    </div>
  );
}

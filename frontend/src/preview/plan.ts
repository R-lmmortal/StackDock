import type { LaunchPlan, Service, Workflow } from '../api';
import { t } from '../i18n/core.ts';

// Only the in-browser demo uses this fixture. Desktop plans come from Workflow::tiers.
export function previewPlan(
  services: Service[], flow: Workflow, name: string | null, wait: boolean, check: boolean,
): LaunchPlan {
  const requested = name ? flow.sets[name] : services.map((s) => s.id);
  if (!requested) throw new Error(t('plan.invalid'));
  const todo = new Set(requested);
  for (const id of todo) for (const dep of flow.requires[id] ?? []) todo.add(dep);
  const rows = services.filter((s) => todo.has(s.id))
    .sort((a, b) => a.auto_start_order - b.auto_start_order || a.sort_order - b.sort_order);
  const tiers: LaunchPlan['tiers'] = [];
  while (todo.size) {
    const ready = rows.filter((s) => todo.has(s.id) && !(flow.requires[s.id] ?? []).some((id) => todo.has(id)));
    if (!ready.length) throw new Error(t('plan.invalid'));
    const tier = ready.filter((s) => s.auto_start_order === ready[0].auto_start_order);
    tiers.push(tier.map(({ id, expected_port: port }) => {
      todo.delete(id);
      const shared = check && port && rows.some((s) => s.id !== id && s.expected_port === port);
      return { id, dependency: !requested.includes(id), issues: shared ? [t('plan.duplicate', { port })] : [] };
    }));
  }
  return { tiers, ordered: wait || !!Object.keys(flow.requires).length || !!Object.keys(flow.probes ?? {}).length };
}

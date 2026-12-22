/**
 * Larger or failing data for checking the interface: add `?scenario=many` to the preview address.
 * It adds a second project with 17 services, one of which never starts.
 */
import type { Service, ServiceKind } from '../api';
import { nowIso, previewState } from './state';

const MODULES: Array<[string, ServiceKind, number | null]> = [
  ['identity-service', 'java_gradle', 9001],
  ['order-service', 'java_gradle', 9002],
  ['inventory-service', 'java_gradle', 9003],
  ['payment-service', 'java_gradle', 9004],
  ['notification-service', 'java_gradle', 9005],
  ['search-service', 'java_gradle', 9006],
  ['report-worker', 'python', null],
  ['recommendation-api', 'python', 8000],
  ['edge-proxy', 'go', 9100],
  ['metrics-collector', 'go', 9101],
  ['merchant-web', 'node', 5174],
  ['storefront-web', 'node', 5175],
  ['storybook', 'node', 6006],
  ['mock-server', 'node', 3001],
  ['a-service-with-a-very-long-module-name', 'java_maven', 9007],
  ['scheduler', 'java_jar', 9008],
  ['tunnel', 'custom', null],
];

/** Fails while starting, to show how errors are reported. */
export const FAILING_SERVICE = 'svc-many-4';

export function applyScenario() {
  if (new URLSearchParams(window.location.search).get('scenario') !== 'many') return;
  const now = nowIso();
  const root = 'E:\\work\\platform';
  previewState.projects.push({
    ...previewState.projects[0],
    id: 'proj-platform',
    name: 'platform-services',
    root_dir: root,
    notes: '',
    sort_order: 1,
  });
  previewState.services.push(
    ...MODULES.map(([name, kind, port], index): Service => ({
      ...previewState.services[0],
      id: `svc-many-${index + 1}`,
      project_id: 'proj-platform',
      name,
      kind,
      root_dir: root,
      working_dir: `${root}\\${name}`,
      module_name: name,
      command: kind === 'node' ? 'pnpm run dev' : `run ${name}`,
      pre_command: '',
      expected_port: port,
      auto_start_order: index < 6 ? 0 : 1,
      sort_order: index,
      created_at: now,
      updated_at: now,
    })),
  );
}

import { projects } from './preview/projects';
import { runtime } from './preview/runtime';
import { inspection } from './preview/inspection';
import { preferences } from './preview/preferences';

import { applyScenario } from './preview/scenarios';
import { nowIso, type PreviewHandlers } from './preview/state';

applyScenario();
const handlers: PreviewHandlers = {
  ...projects,
  ...runtime,
  ...inspection,
  ...preferences,
  start_service: runtime.run_service_build_action,
  restart_service: runtime.run_service_build_action,
};

export async function previewCall<T>(cmd: string, args?: Record<string, unknown>): Promise<T> {
  return handlers[cmd]?.({ args, now: nowIso(), previewCall }) as T;
}

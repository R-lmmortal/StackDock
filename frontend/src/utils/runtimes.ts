import type { Project, Service, ServiceKind, Toolchain } from '../api';

export type RuntimeKind = 'node' | 'python' | 'go';

/** Services of these kinds run on a toolchain that can be chosen per service and per project. */
export function runtimeKind(kind: ServiceKind): RuntimeKind | null {
  return kind === 'node' || kind === 'python' || kind === 'go' ? kind : null;
}

/** The toolchain a service uses unless it chooses one itself: project default, then global. */
export function inheritedRuntime(
  kind: RuntimeKind,
  project: Project | undefined,
  toolchains: Toolchain[],
): { tc: Toolchain; source: 'project' | 'global' } | null {
  const sameKind = toolchains.filter((tc) => tc.kind === kind);
  const projectId = project?.[`default_${kind}_id`];
  const own = sameKind.find((tc) => tc.id === projectId);
  if (own) return { tc: own, source: 'project' };
  const global = sameKind.find((tc) => tc.is_default);
  return global ? { tc: global, source: 'global' } : null;
}

/** `shop` for a conda environment, else a short version such as `Python 3.11` or `Node 20`. */
export function runtimeBadge(tc: Toolchain): string {
  const conda = tc.name.match(/\(Conda: (.+)\)$/);
  if (conda) return conda[1];
  const [major, minor] = tc.version.split('.');
  if (!major) return tc.name;
  if (tc.kind === 'node') return `Node ${major}`;
  const label = tc.kind === 'go' ? 'Go' : 'Python';
  return minor ? `${label} ${major}.${minor}` : `${label} ${major}`;
}

/** What a service row shows when a runtime was chosen for the service or its project. */
export function chosenRuntime(
  service: Service,
  project: Project | undefined,
  toolchains: Toolchain[],
): { badge: string; name: string; own: boolean } | null {
  const kind = runtimeKind(service.kind);
  if (!kind) return null;
  const own = toolchains.find((tc) => tc.kind === kind && tc.id === service.runtime_id);
  if (own) return { badge: runtimeBadge(own), name: own.name, own: true };
  // A project's .venv comes before its default Python, and only the backend knows whether there
  // is one, so the default is not shown as if it were in use.
  if (kind === 'python') return null;
  const inherited = inheritedRuntime(kind, project, toolchains);
  return inherited?.source === 'project'
    ? { badge: runtimeBadge(inherited.tc), name: inherited.tc.name, own: false }
    : null;
}

/** Names for a list. Equal names, such as two environments called `dev`, also show their path. */
export function toolchainOptions(toolchains: Toolchain[]): { id: string; label: string }[] {
  const label = (tc: Toolchain) =>
    tc.version && !tc.name.includes(tc.version) ? `${tc.name} (${tc.version})` : tc.name;
  return toolchains.map((tc) => {
    const same = toolchains.filter((other) => label(other) === label(tc)).length > 1;
    return { id: tc.id, label: same ? `${label(tc)} · ${tc.home_path}` : label(tc) };
  });
}

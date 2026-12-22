import type { LaunchProgress, Service, ServiceRuntimeSnapshot } from '../api';

/** How long the "ready" note replaces the usual details of a service. */
const READY_NOTE_MS = 10_000;
/** Past this, a port that never opened is more likely a wrong setting than a slow start. */
const WAIT_NOTE_MS = 180_000;

export type LaunchPhase =
  | { kind: 'queued' | 'building' | 'starting' | 'buildFailed' | 'startFailed' | 'crashed' }
  | { kind: 'waiting'; port: number; other: number | null }
  | { kind: 'ready'; seconds: number };

export function isUp(snap: ServiceRuntimeSnapshot | undefined): boolean {
  return snap?.status === 'running' || snap?.status === 'starting';
}

/** What a service is doing on its way up, or null when there is nothing to tell. */
export function launchPhase(
  service: Pick<Service, 'id' | 'expected_port'>,
  snap: ServiceRuntimeSnapshot | undefined,
  batch: LaunchProgress | undefined,
  now: number,
): LaunchPhase | null {
  if (snap?.status === 'crashed') {
    if (snap.is_prebuilding) return { kind: 'buildFailed' };
    return { kind: snap.ready_at ? 'crashed' : 'startFailed' };
  }
  if (!snap || !isUp(snap)) {
    return snap?.status !== 'stopping' && batch?.queued.includes(service.id)
      ? { kind: 'queued' }
      : null;
  }
  if (snap.is_prebuilding) return { kind: 'building' };
  const started = Date.parse(snap.started_at ?? '');
  if (snap.ready_at) {
    const ready = Date.parse(snap.ready_at);
    if (now - ready >= READY_NOTE_MS) return null;
    return { kind: 'ready', seconds: Math.max(0, Math.round((ready - started) / 1000)) };
  }
  if (snap.status === 'running' && service.expected_port) {
    if (now - started >= WAIT_NOTE_MS) return null;
    const other = snap.detected_ports.find((port) => port !== service.expected_port) ?? null;
    return { kind: 'waiting', port: service.expected_port, other };
  }
  return snap.status === 'starting' ? { kind: 'starting' } : null;
}

export function isPending(phase: LaunchPhase | null): boolean {
  return phase !== null && ['queued', 'building', 'starting', 'waiting'].includes(phase.kind);
}

/** Ready services out of those being started, while any of a project's services is on its way. */
export function launchCount(
  services: Service[],
  snapshots: Record<string, ServiceRuntimeSnapshot>,
  batch: LaunchProgress | undefined,
  now: number,
): { ready: number; total: number } | null {
  let ready = 0;
  let total = 0;
  let pending = false;
  for (const service of services) {
    const phase = launchPhase(service, snapshots[service.id], batch, now);
    if (isPending(phase)) pending = true;
    else if (isUp(snapshots[service.id])) ready += 1;
    else if (phase?.kind !== 'startFailed' && phase?.kind !== 'buildFailed') continue;
    total += 1;
  }
  return pending ? { ready, total } : null;
}

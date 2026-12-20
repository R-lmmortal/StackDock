import type { ServiceRuntimeSnapshot } from '../api';

/**
 * Merges an incoming status/runtime snapshot with the previous snapshot for the same service,
 * preserving live `log_stats` populated by `service-metrics` unless a fresh run is starting.
 */
export function mergeRuntimeSnapshot(
  existing: ServiceRuntimeSnapshot | undefined,
  incoming: ServiceRuntimeSnapshot,
): ServiceRuntimeSnapshot {
  if (incoming.log_stats || incoming.status === 'starting' || !existing?.log_stats) {
    return incoming;
  }
  return { ...incoming, log_stats: existing.log_stats };
}

/**
 * Reconciles previous snapshots, a newly fetched full snapshot list (if any), and concurrent
 * `service-status` events captured while the refresh was in flight, pruning deleted services.
 */
export function mergeRefreshedSnapshots(
  prev: Record<string, ServiceRuntimeSnapshot>,
  fetchedSnaps: readonly ServiceRuntimeSnapshot[] | null,
  statusUpdates: ReadonlyMap<string, ServiceRuntimeSnapshot>,
  validIds: ReadonlySet<string>,
): Record<string, ServiceRuntimeSnapshot> {
  const next: Record<string, ServiceRuntimeSnapshot> = {};
  if (fetchedSnaps) {
    for (const snap of fetchedSnaps) {
      if (!validIds.has(snap.service_id)) continue;
      next[snap.service_id] = mergeRuntimeSnapshot(prev[snap.service_id], snap);
    }
  } else {
    for (const [id, snap] of Object.entries(prev)) {
      if (validIds.has(id)) next[id] = snap;
    }
  }
  for (const [id, snap] of statusUpdates.entries()) {
    if (!validIds.has(id)) continue;
    next[id] = mergeRuntimeSnapshot(next[id] ?? prev[id], snap);
  }
  return next;
}

export interface RefreshScheduler {
  enqueue: (kind: string, immediate?: boolean) => Promise<void>;
  dispose: () => void;
}

/**
 * Serializes and coalesces refresh requests so a narrow `state-changed` event (e.g. `activity`
 * or `settings`) can never cancel or discard an in-flight broader refresh (e.g. `all` or `projects`).
 */
export function createRefreshScheduler(
  runBatch: (kinds: Set<string>) => Promise<void>,
  debounceMs = 80,
): RefreshScheduler {
  const pending = new Set<string>();
  let timer: ReturnType<typeof setTimeout> | undefined;
  let drainPromise: Promise<void> | null = null;
  let disposed = false;

  const clearTimer = () => {
    if (timer !== undefined) {
      clearTimeout(timer);
      timer = undefined;
    }
  };

  const drain = (): Promise<void> => {
    if (drainPromise) return drainPromise;
    drainPromise = (async () => {
      try {
        while (!disposed && pending.size > 0) {
          const batch = new Set(pending);
          pending.clear();
          await runBatch(batch);
        }
      } finally {
        drainPromise = null;
        if (!disposed && pending.size > 0 && timer === undefined) {
          timer = setTimeout(() => {
            timer = undefined;
            void drain();
          }, debounceMs);
        }
      }
    })();
    return drainPromise;
  };

  return {
    enqueue(kind: string, immediate = false): Promise<void> {
      if (disposed) return Promise.resolve();
      pending.add(kind);
      if (immediate) {
        clearTimer();
        return drain();
      }
      if (drainPromise) return drainPromise;
      if (timer === undefined) {
        timer = setTimeout(() => {
          timer = undefined;
          void drain();
        }, debounceMs);
      }
      return Promise.resolve();
    },
    dispose() {
      disposed = true;
      clearTimer();
      pending.clear();
    },
  };
}

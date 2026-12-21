/** Live backend event streams: state-change refreshes, service status and resource metrics. */
import React from 'react';
import {
  subscribeServiceMetrics,
  subscribeServiceStatus,
  subscribeStateChanged,
  type ServiceRuntimeSnapshot,
  type ServiceTelemetryPoint,
} from '../api';
import {
  createRefreshScheduler,
  mergeRuntimeSnapshot,
  type RefreshScheduler,
} from '../utils/refreshSync';

interface RuntimeEventTargets {
  refreshRef: React.RefObject<(kinds: Set<string>) => Promise<void>>;
  schedulerRef: React.RefObject<RefreshScheduler | null>;
  mountedRef: React.RefObject<boolean>;
  validIds: React.RefObject<Set<string> | null>;
  latestStatus: React.RefObject<Map<string, ServiceRuntimeSnapshot>>;
  setSnapshots: React.Dispatch<React.SetStateAction<Record<string, ServiceRuntimeSnapshot>>>;
  setTelemetryByService: React.Dispatch<
    React.SetStateAction<Record<string, ServiceTelemetryPoint[]>>
  >;
}

/**
 * Subscribes once on mount. Every argument is a ref or a state setter, so the
 * subscriptions never need to be rebuilt.
 */
export function useRuntimeEvents({
  refreshRef,
  schedulerRef,
  mountedRef,
  validIds,
  latestStatus,
  setSnapshots,
  setTelemetryByService,
}: RuntimeEventTargets) {
  React.useEffect(() => {
    mountedRef.current = true;
    let cancelled = false;
    let unlistenState: (() => void) | null = null;
    let unlistenStatus: (() => void) | null = null;
    let unlistenMetrics: (() => void) | null = null;

    const scheduler = createRefreshScheduler((kinds) => refreshRef.current(kinds), 80);
    schedulerRef.current = scheduler;

    subscribeStateChanged((kind) => {
      if (!cancelled) {
        void scheduler.enqueue(kind, false);
      }
    }).then((fn) => {
      if (cancelled) fn();
      else unlistenState = fn;
    });

    subscribeServiceStatus((snap) => {
      if (cancelled || (validIds.current && !validIds.current.has(snap.service_id))) return;
      latestStatus.current.set(snap.service_id, snap);
      setSnapshots((prev) => ({
        ...prev,
        [snap.service_id]: mergeRuntimeSnapshot(prev[snap.service_id], snap),
      }));
      if (snap.status === 'starting') {
        setTelemetryByService((prev) => ({ ...prev, [snap.service_id]: [] }));
      }
    }).then((fn) => {
      if (cancelled) fn();
      else unlistenStatus = fn;
    });

    subscribeServiceMetrics((points) => {
      points = points.filter((pt) => !validIds.current || validIds.current.has(pt.service_id));
      if (cancelled || points.length === 0) return;
      setSnapshots((prev) => {
        const next = { ...prev };
        let changed = false;
        for (const pt of points) {
          const cur = next[pt.service_id];
          if (cur) {
            next[pt.service_id] = {
              ...cur,
              memory_mb: pt.memory_mb,
              cpu_percent: pt.cpu_percent,
              process_count: pt.process_count,
              stale_kind: pt.stale_kind,
              stale_reason: pt.stale_reason,
              log_stats: pt.log_stats,
            };
            changed = true;
          }
        }
        return changed ? next : prev;
      });
      setTelemetryByService((prev) => {
        const next = { ...prev };
        for (const pt of points) {
          const cur = next[pt.service_id] ?? [];
          const appended = [
            ...cur,
            {
              ts: pt.ts || new Date().toISOString(),
              memory_mb: pt.memory_mb ?? 0,
              cpu_percent: pt.cpu_percent ?? 0,
              process_count: pt.process_count,
            },
          ];
          next[pt.service_id] =
            appended.length > 60 ? appended.slice(appended.length - 60) : appended;
        }
        return next;
      });
    }).then((fn) => {
      if (cancelled) fn();
      else unlistenMetrics = fn;
    });

    void scheduler.enqueue('all', true);

    return () => {
      cancelled = true;
      mountedRef.current = false;
      scheduler.dispose();
      if (schedulerRef.current === scheduler) schedulerRef.current = null;
      if (unlistenState) unlistenState();
      if (unlistenStatus) unlistenStatus();
      if (unlistenMetrics) unlistenMetrics();
    };
    // Subscribed once on mount; every dependency is a ref or a stable state setter.
  }, []);
}

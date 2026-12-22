import type { HealthSample, ServiceRuntimeSnapshot } from '../api';

export function summarizeHealth(samples: HealthSample[]) {
  const passed = samples.filter((s) => !s.reason);
  return {
    total: samples.length,
    failed: samples.length - passed.length,
    rate: samples.length ? Math.round(100 * passed.length / samples.length) : null,
    latency: passed.length
      ? Math.round(passed.reduce((sum, s) => sum + s.latency_ms, 0) / passed.length)
      : null,
  };
}

// Status events can arrive between two refreshes of the monitor panel.
export function recentHealth(history: HealthSample[], current?: HealthSample | null) {
  if (!current || history.at(-1)?.checked_at === current.checked_at) return history;
  if (history.length && Date.parse(current.checked_at) < Date.parse(history.at(-1)!.checked_at)) {
    return history;
  }
  return [...history.slice(-59), current];
}

/** A service that needs attention: it crashed, or its health check keeps failing. */
export function isAbnormal(snap: ServiceRuntimeSnapshot | undefined): boolean {
  return snap?.status === 'crashed' || Boolean(snap?.health?.unhealthy);
}

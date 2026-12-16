import React from 'react';
import type { ServiceTelemetryPoint } from '../api';

export const MEM_STOPS = [60, 100, 150, 200, 300, 400, 500, 600, 800, 1000, 1500, 2000, 3000, 4000];
export const CPU_STOPS = [10, 20, 40, 60, 80, 100];

/** The sampler ticks every 3 s; charts keep the last 60 points (3 minutes). */
const MAX_POINTS = 60;

export function computeNiceCeiling(rawMax: number, stops: number[]): number {
  const padded = rawMax * 1.22;
  for (const stop of stops) {
    if (padded <= stop) return stop;
  }
  return Math.ceil(padded / 500) * 500;
}

export function formatClock(iso: string): string {
  const d = new Date(iso);
  if (Number.isNaN(d.getTime())) return '--:--:--';
  return [d.getHours(), d.getMinutes(), d.getSeconds()]
    .map((n) => String(n).padStart(2, '0'))
    .join(':');
}

/** Append live points that are newer than the fetched history. */
export function mergeTelemetry(
  history: ServiceTelemetryPoint[],
  live: ServiceTelemetryPoint[],
): ServiceTelemetryPoint[] {
  if (live.length === 0) return history;
  if (history.length === 0) return live;
  const lastTs = history[history.length - 1].ts;
  const extra = live.filter((p) => p.ts > lastTs);
  const merged = extra.length > 0 ? [...history, ...extra] : history;
  return merged.length > MAX_POINTS ? merged.slice(merged.length - MAX_POINTS) : merged;
}

/** Real pixel width of an element, so SVG text and strokes are drawn unscaled. */
export function useElementWidth(fallback: number) {
  const [width, setWidth] = React.useState(fallback);
  const ref = React.useCallback((el: HTMLElement | null) => {
    if (!el) return;
    const measure = () => setWidth(Math.max(1, Math.round(el.getBoundingClientRect().width)));
    measure();
    const observer = new ResizeObserver(measure);
    observer.observe(el);
    return () => observer.disconnect();
  }, []);
  return [ref, width] as const;
}

import { listen } from '@tauri-apps/api/event';
import { isTauriRuntime, previewBus } from './runtime';
import type { LogBatchEvent, ServiceMetricPoint, ServiceRuntimeSnapshot } from './types';

export async function subscribeStateChanged(onChange: (kind: string) => void): Promise<() => void> {
  if (!isTauriRuntime()) {
    const handler = () => onChange('all');
    previewBus.addEventListener('state-changed', handler);
    return () => previewBus.removeEventListener('state-changed', handler);
  }
  return listen<{ kind: string }>('state-changed', (e) => onChange(e.payload.kind));
}

/** An ordered start runs in the background, so its failure arrives as an event. */
export async function subscribeProjectStartFailed(
  onFailed: (message: string) => void,
): Promise<() => void> {
  if (!isTauriRuntime()) return () => {};
  return listen<string>('project-start-failed', (e) => onFailed(e.payload));
}

export async function subscribeLaunchProgress(onChange: () => void): Promise<() => void> {
  if (!isTauriRuntime()) {
    previewBus.addEventListener('launch-progress', onChange);
    return () => previewBus.removeEventListener('launch-progress', onChange);
  }
  return listen('launch-progress', onChange);
}

export async function subscribeServiceStatus(
  onStatus: (snap: ServiceRuntimeSnapshot) => void,
): Promise<() => void> {
  if (!isTauriRuntime()) {
    const handler = (e: Event) => onStatus((e as CustomEvent<ServiceRuntimeSnapshot>).detail);
    previewBus.addEventListener('service-status', handler);
    return () => previewBus.removeEventListener('service-status', handler);
  }
  return listen<ServiceRuntimeSnapshot>('service-status', (e) => onStatus(e.payload));
}

export async function subscribeServiceLogsBatch(
  onBatch: (batch: LogBatchEvent) => void,
): Promise<() => void> {
  if (!isTauriRuntime()) {
    const handler = (e: Event) => onBatch((e as CustomEvent<LogBatchEvent>).detail);
    previewBus.addEventListener('service-logs-batch', handler);
    return () => previewBus.removeEventListener('service-logs-batch', handler);
  }
  return listen<LogBatchEvent>('service-logs-batch', (e) => onBatch(e.payload));
}

export async function subscribeServiceMetrics(
  onMetrics: (points: ServiceMetricPoint[]) => void,
): Promise<() => void> {
  if (!isTauriRuntime()) {
    const handler = (e: Event) => onMetrics((e as CustomEvent<ServiceMetricPoint[]>).detail);
    previewBus.addEventListener('service-metrics', handler);
    return () => previewBus.removeEventListener('service-metrics', handler);
  }
  return listen<ServiceMetricPoint[]>('service-metrics', (e) => onMetrics(e.payload));
}

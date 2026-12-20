import React from 'react';
import { HealthHistory } from './HealthHistory';
import {
  Activity,
  AlertTriangle,
  Clock,
  Cpu,
  ExternalLink,
  HardDrive,
  Network,
  Play,
  RefreshCw,
  Skull,
  Terminal,
} from 'lucide-react';
import {
  api,
  openExternalUrl,
  type LogEntry,
  type PortEntry,
  type Service,
  type ServiceMonitorData,
  type ServiceRuntimeSnapshot,
  type ServiceTelemetryPoint,
} from '../api';
import {
  computeNiceCeiling,
  CPU_STOPS,
  formatClock,
  MEM_STOPS,
  mergeTelemetry,
  useElementWidth,
} from '../utils/telemetry';
import { Button, Tag } from './UiPrimitives';
import { useI18n } from '../i18n';

function formatUptime(startedAt: string | null | undefined, nowMs: number): string {
  if (!startedAt) return '—';
  const start = Date.parse(startedAt);
  if (Number.isNaN(start)) return '—';
  const sec = Math.max(0, Math.floor((nowMs - start) / 1000));
  const h = Math.floor(sec / 3600);
  const m = Math.floor((sec % 3600) / 60);
  const s = sec % 60;
  if (h > 0) {
    return `${String(h).padStart(2, '0')}:${String(m).padStart(2, '0')}:${String(s).padStart(2, '0')}`;
  }
  return `${String(m).padStart(2, '0')}:${String(s).padStart(2, '0')}`;
}

function formatCompactMb(val: number): string {
  return val >= 100 ? String(Math.round(val)) : val.toFixed(1);
}

function TelemetryAreaChart({
  title,
  unit,
  colorVar,
  points,
  accessor,
  stops,
  fallbackValueLabel,
  subLabel,
  emptyHint,
  isHistorical = false,
}: {
  title: string;
  unit: string;
  colorVar: string;
  points: ServiceTelemetryPoint[];
  accessor: (p: ServiceTelemetryPoint) => number;
  stops: number[];
  fallbackValueLabel: string;
  subLabel: string;
  emptyHint: string;
  isHistorical?: boolean;
}) {
  const { t } = useI18n();
  const [hoverIdx, setHoverIdx] = React.useState<number | null>(null);
  const gradId = React.useId();

  const [plotRef, W] = useElementWidth(420);
  const H = 196;
  const PAD_L = 38;
  const PAD_R = 12;
  const PAD_T = 12;
  const PAD_B = 24;
  const innerW = Math.max(40, W - PAD_L - PAD_R);
  const innerH = H - PAD_T - PAD_B;

  const values = points.map(accessor);
  const rawMax = values.length > 0 ? Math.max(...values) : 0;
  const yMax = computeNiceCeiling(rawMax, stops);

  const coords = React.useMemo(() => {
    if (points.length === 0) return [];
    const denom = Math.max(1, points.length - 1);
    return points.map((p, idx) => {
      const val = accessor(p);
      const x = PAD_L + (points.length === 1 ? innerW : (idx / denom) * innerW);
      const y = PAD_T + innerH - (Math.min(val, yMax) / yMax) * innerH;
      return { x, y, val, ts: p.ts };
    });
  }, [points, accessor, innerW, innerH, yMax]);

  const linePath = React.useMemo(() => {
    if (coords.length === 0) return '';
    if (coords.length === 1) {
      return `M ${PAD_L} ${coords[0].y.toFixed(1)} L ${coords[0].x.toFixed(1)} ${coords[0].y.toFixed(1)}`;
    }
    return coords
      .map((c, i) => `${i === 0 ? 'M' : 'L'} ${c.x.toFixed(1)} ${c.y.toFixed(1)}`)
      .join(' ');
  }, [coords]);

  const areaPath = React.useMemo(() => {
    if (!linePath || coords.length === 0) return '';
    const baseY = (PAD_T + innerH).toFixed(1);
    const firstX = coords.length === 1 ? PAD_L : coords[0].x;
    const lastX = coords[coords.length - 1].x;
    return `${linePath} L ${lastX.toFixed(1)} ${baseY} L ${firstX.toFixed(1)} ${baseY} Z`;
  }, [linePath, coords, innerH]);

  const activePoint = hoverIdx !== null && coords[hoverIdx] ? coords[hoverIdx] : null;
  const latestPoint = coords.length > 0 ? coords[coords.length - 1] : null;
  const formatVal = (val: number) => `${val.toFixed(1)}${unit === '%' ? '%' : ` ${unit}`}`;
  const displayValue = activePoint
    ? formatVal(activePoint.val)
    : latestPoint
      ? formatVal(latestPoint.val)
      : fallbackValueLabel;

  const handleMouseMove = (e: React.MouseEvent<SVGSVGElement>) => {
    if (coords.length === 0) return;
    const rect = e.currentTarget.getBoundingClientRect();
    const relX = ((e.clientX - rect.left) / rect.width) * W;
    let bestIdx = 0;
    let bestDist = Infinity;
    for (let i = 0; i < coords.length; i++) {
      const dist = Math.abs(coords[i].x - relX);
      if (dist < bestDist) {
        bestDist = dist;
        bestIdx = i;
      }
    }
    setHoverIdx(bestIdx);
  };

  const tooltipLeftPct = activePoint ? Math.min(82, Math.max(18, (activePoint.x / W) * 100)) : 50;

  return (
    <div className="flex flex-col rounded-lg border border-[var(--ds-hairline)] bg-[var(--ds-surface-raised)] p-4 shadow-[var(--ds-card-shadow)]">
      <div className="mb-3 flex items-start justify-between gap-2">
        <div className="min-w-0">
          <div className="flex items-center gap-2">
            <span className="text-sm font-semibold text-[var(--ds-fg)]">{title}</span>
            {isHistorical && <Tag tone="neutral">{t('monitor.historicalTag')}</Tag>}
          </div>
          <div className="mt-0.5 truncate text-2xs text-[var(--ds-fg-3)]">{subLabel}</div>
        </div>
        <div className="shrink-0 text-right">
          <div
            style={{ color: colorVar }}
            className="font-mono-code text-base font-semibold tabular-nums"
          >
            {displayValue}
          </div>
          <div className="font-mono-code text-2xs text-[var(--ds-fg-3)] tabular-nums">
            {activePoint
              ? formatClock(activePoint.ts)
              : points.length > 0
                ? t('monitor.recentSeconds', { sec: points.length * 3 })
                : t('monitor.sampleEvery3s')}
          </div>
        </div>
      </div>

      {coords.length === 0 ? (
        <div className="flex h-[196px] items-center justify-center rounded-md border border-dashed border-[var(--ds-hairline-strong)] bg-[var(--ds-surface)]/45 px-4 text-center text-xs text-[var(--ds-fg-3)]">
          {emptyHint}
        </div>
      ) : (
        <div ref={plotRef} className="relative">
          {activePoint && (
            <div
              style={{ left: `${tooltipLeftPct}%` }}
              className="pointer-events-none absolute top-1 z-10 -translate-x-1/2 rounded-md border border-[var(--ds-hairline-strong)] bg-[var(--ds-canvas)]/95 px-2.5 py-1 shadow-[var(--ds-workspace-shadow)]"
            >
              <div className="flex items-center gap-2 whitespace-nowrap font-mono-code text-2xs tabular-nums">
                <span className="text-[var(--ds-fg-3)]">{formatClock(activePoint.ts)}</span>
                <span style={{ color: colorVar }} className="font-semibold">
                  {formatVal(activePoint.val)}
                </span>
              </div>
            </div>
          )}
          <svg
            width={W}
            height={H}
            onMouseMove={handleMouseMove}
            onMouseLeave={() => setHoverIdx(null)}
            className="block select-none overflow-visible"
          >
            <defs>
              <linearGradient id={gradId} x1="0" y1="0" x2="0" y2="1">
                <stop offset="0%" stopColor={colorVar} stopOpacity="0.16" />
                <stop offset="100%" stopColor={colorVar} stopOpacity="0.01" />
              </linearGradient>
            </defs>

            {[0, 0.25, 0.5, 0.75, 1].map((ratio) => {
              const y = PAD_T + innerH * (1 - ratio);
              const rawTick = yMax * ratio;
              const tick =
                Number.isInteger(rawTick) || rawTick >= 20
                  ? String(Math.round(rawTick))
                  : rawTick.toFixed(1).replace(/\.0$/, '');
              return (
                <g key={ratio}>
                  <line
                    x1={PAD_L}
                    y1={y}
                    x2={W - PAD_R}
                    y2={y}
                    stroke="var(--ds-hairline-strong)"
                    strokeDasharray={ratio === 0 ? undefined : '3 3'}
                    strokeOpacity={ratio === 0 ? 0.85 : 0.6}
                    strokeWidth="0.85"
                  />
                  <text
                    x={PAD_L - 7}
                    y={y + 3.5}
                    textAnchor="end"
                    fill="var(--ds-fg-3)"
                    className="font-mono-code text-2xs"
                  >
                    {tick}
                  </text>
                </g>
              );
            })}

            <path d={areaPath} fill={`url(#${gradId})`} />
            <path
              d={linePath}
              fill="none"
              stroke={colorVar}
              strokeWidth="1.85"
              strokeLinejoin="round"
              strokeLinecap="round"
            />

            <text
              x={PAD_L}
              y={H - 4}
              fill="var(--ds-fg-3)"
              className="font-mono-code text-2xs"
            >
              {formatClock(coords[0].ts)}
            </text>
            <text
              x={W - PAD_R}
              y={H - 4}
              textAnchor="end"
              fill="var(--ds-fg-3)"
              className="font-mono-code text-2xs"
            >
              {formatClock(coords[coords.length - 1].ts)}
            </text>

            {activePoint && (
              <g>
                <line
                  x1={activePoint.x}
                  y1={PAD_T}
                  x2={activePoint.x}
                  y2={PAD_T + innerH}
                  stroke={colorVar}
                  strokeOpacity="0.45"
                  strokeWidth="1"
                  strokeDasharray="2 2"
                />
                <circle
                  cx={activePoint.x}
                  cy={activePoint.y}
                  r="4"
                  fill="var(--ds-surface-raised)"
                  stroke={colorVar}
                  strokeWidth="2"
                />
              </g>
            )}
          </svg>
        </div>
      )}
    </div>
  );
}

export function ServiceMonitorTab({
  service,
  snapshot,
  runtimeLabel,
  liveTelemetry,
  logs,
  nowMs,
  onStart,
  onJumpToLogs,
  onToast,
}: {
  service: Service;
  snapshot: ServiceRuntimeSnapshot | undefined;
  runtimeLabel?: string;
  liveTelemetry: ServiceTelemetryPoint[];
  logs: LogEntry[];
  nowMs: number;
  onStart: () => void;
  onJumpToLogs: (filter?: 'all' | 'error' | 'warn') => void;
  onToast: (msg: string, tone?: 'ok' | 'error') => void;
}) {
  const { t } = useI18n();
  const [monitor, setMonitor] = React.useState<ServiceMonitorData | null>(null);
  const [loading, setLoading] = React.useState(false);
  const [killingPid, setKillingPid] = React.useState<number | null>(null);
  const reqSeqRef = React.useRef(0);
  const mountedRef = React.useRef(true);

  React.useEffect(() => {
    mountedRef.current = true;
    return () => {
      mountedRef.current = false;
    };
  }, []);

  const isRunning = snapshot?.status === 'running' || snapshot?.status === 'starting';

  const loadMonitor = React.useCallback(async () => {
    const seq = ++reqSeqRef.current;
    setLoading(true);
    try {
      const data = await api.getServiceMonitor(service.id);
      if (!mountedRef.current || seq !== reqSeqRef.current) return;
      setMonitor(data);
    } catch (err) {
      if (!mountedRef.current || seq !== reqSeqRef.current) return;
      onToast(err instanceof Error ? err.message : t('monitor.loadFailed'), 'error');
    } finally {
      if (mountedRef.current && seq === reqSeqRef.current) {
        setLoading(false);
      }
    }
  }, [service.id, onToast, t]);

  React.useEffect(() => {
    loadMonitor();
  }, [loadMonitor, snapshot?.status]);

  React.useEffect(() => {
    if (!isRunning) return;
    const id = window.setInterval(loadMonitor, 6000);
    return () => window.clearInterval(id);
  }, [isRunning, loadMonitor]);

  const chartPoints = React.useMemo(() => {
    return mergeTelemetry(monitor?.history ?? [], liveTelemetry);
  }, [monitor?.history, liveTelemetry]);

  const latestPoint = chartPoints.length > 0 ? chartPoints[chartPoints.length - 1] : null;
  const currentMem =
    latestPoint && latestPoint.memory_mb > 0
      ? latestPoint.memory_mb
      : (snapshot?.memory_mb ?? monitor?.snapshot.memory_mb ?? null);
  const currentCpu =
    latestPoint !== null
      ? latestPoint.cpu_percent
      : (snapshot?.cpu_percent ?? monitor?.snapshot.cpu_percent ?? null);

  const peakMem = React.useMemo(() => {
    const vals = chartPoints.map((p) => p.memory_mb).filter((v) => v > 0);
    if (vals.length === 0) return monitor?.peak_memory_mb ?? currentMem;
    return Math.max(...vals);
  }, [chartPoints, monitor?.peak_memory_mb, currentMem]);

  const avgMem = React.useMemo(() => {
    const vals = chartPoints.map((p) => p.memory_mb).filter((v) => v > 0);
    if (vals.length === 0) return monitor?.avg_memory_mb ?? currentMem;
    return Math.round((vals.reduce((a, b) => a + b, 0) / vals.length) * 10) / 10;
  }, [chartPoints, monitor?.avg_memory_mb, currentMem]);

  const peakCpu = React.useMemo(() => {
    const vals = chartPoints.map((p) => p.cpu_percent);
    if (vals.length === 0) return monitor?.peak_cpu_percent ?? currentCpu;
    return Math.max(...vals);
  }, [chartPoints, monitor?.peak_cpu_percent, currentCpu]);

  const logStats = React.useMemo(() => {
    if (logs.length > 0) {
      let err = 0;
      let warn = 0;
      for (const l of logs) {
        if (l.level === 'error') err++;
        else if (l.level === 'warn') warn++;
      }
      return { total: logs.length, error_count: err, warn_count: warn };
    }
    return monitor?.log_stats ?? { total: 0, error_count: 0, warn_count: 0 };
  }, [logs, monitor?.log_stats]);

  const totalProcMem = React.useMemo(
    () => (monitor?.processes ?? []).reduce((acc, p) => acc + p.memory_mb, 0),
    [monitor?.processes],
  );

  const handleKillConflict = async (pid: number, port: number) => {
    setKillingPid(pid);
    try {
      await api.killPortProcess(pid);
      if (!mountedRef.current) return;
      onToast(t('monitor.killedConflict', { port, pid }));
      await loadMonitor();
    } catch (err) {
      if (mountedRef.current) {
        onToast(err instanceof Error ? err.message : t('monitor.killConflictFailed'), 'error');
      }
    } finally {
      if (mountedRef.current) {
        setKillingPid(null);
      }
    }
  };

  const isCrashed = snapshot?.status === 'crashed';
  const showMergedStoppedState = !isRunning && chartPoints.length === 0;
  const metaSummary = [
    runtimeLabel,
    service.expected_port ? `TCP :${service.expected_port}` : null,
  ]
    .filter(Boolean)
    .join(' · ');

  return (
    <div className="@container detail-scroll min-h-0 flex-1 overflow-y-auto pb-6 pt-1">
      <div className="space-y-4">
        {/* Independent 4-Card KPI Grid with prominent tabular metrics */}
        <div className="grid grid-cols-1 gap-3 @sm:grid-cols-2 @2xl:grid-cols-4">
          <div className="min-w-0 rounded-lg border border-[var(--ds-hairline)] bg-[var(--ds-surface-raised)] p-4 shadow-[var(--ds-card-shadow)]">
            <div className="flex items-center justify-between gap-2 text-xs font-medium text-[var(--ds-fg-2)]">
              <span className="truncate">{t('monitor.kpiUptime')}</span>
              {monitor?.tcp_latency_ms !== null && monitor?.tcp_latency_ms !== undefined ? (
                <span
                  title={t('monitor.latencyTitle')}
                  className="inline-flex shrink-0 items-center gap-1 whitespace-nowrap font-mono-code text-2xs text-[var(--ds-ok-text)]"
                >
                  <span className="h-1.5 w-1.5 rounded-full bg-[var(--ds-ok)]" />
                  {monitor.tcp_latency_ms.toFixed(1)} ms
                </span>
              ) : (
                <Clock className="h-3.5 w-3.5 shrink-0 text-[var(--ds-fg-3)]" />
              )}
            </div>
            <div className="mt-2 font-mono-code text-xl font-semibold leading-7 tracking-tight text-[var(--ds-fg)] tabular-nums">
              {isRunning ? formatUptime(snapshot?.started_at, nowMs) : '—'}
            </div>
            <div className="mt-1.5 truncate font-mono-code text-2xs text-[var(--ds-fg-3)]">
              {isRunning && snapshot?.pid
                ? `PID ${snapshot.pid}`
                : isCrashed
                  ? snapshot?.exit_code !== null && snapshot?.exit_code !== undefined
                    ? t('monitor.crashedWithCode', { code: snapshot.exit_code })
                    : t('status.crashed')
                  : t('monitor.stoppedWaiting')}
            </div>
          </div>

          <div className="min-w-0 rounded-lg border border-[var(--ds-hairline)] bg-[var(--ds-surface-raised)] p-4 shadow-[var(--ds-card-shadow)]">
            <div className="flex items-center justify-between gap-2 text-xs font-medium text-[var(--ds-fg-2)]">
              <span>{t('monitor.kpiMemory')}</span>
              <HardDrive className="h-3.5 w-3.5 shrink-0 text-[var(--ds-fg-3)]" />
            </div>
            <div className="mt-2 flex items-baseline gap-1 font-mono-code text-xl font-semibold leading-7 tracking-tight text-[var(--ds-fg)] tabular-nums">
              {currentMem !== null && currentMem > 0 ? (
                <>
                  <span>{currentMem.toFixed(1)}</span>
                  <span className="text-xs font-medium text-[var(--ds-fg-3)]">MB</span>
                </>
              ) : (
                <span>—</span>
              )}
            </div>
            <div className="mt-1.5 truncate text-2xs text-[var(--ds-fg-3)] tabular-nums">
              {peakMem
                ? t('monitor.memPeakAvg', {
                    peak: formatCompactMb(peakMem),
                    avg: formatCompactMb(avgMem ?? peakMem),
                  })
                : t('monitor.sampleAfterStart')}
            </div>
          </div>

          <div className="min-w-0 rounded-lg border border-[var(--ds-hairline)] bg-[var(--ds-surface-raised)] p-4 shadow-[var(--ds-card-shadow)]">
            <div className="flex items-center justify-between gap-2 text-xs font-medium text-[var(--ds-fg-2)]">
              <span>{t('monitor.kpiCpu')}</span>
              <Cpu className="h-3.5 w-3.5 shrink-0 text-[var(--ds-fg-3)]" />
            </div>
            <div className="mt-2 flex items-baseline gap-0.5 font-mono-code text-xl font-semibold leading-7 tracking-tight text-[var(--ds-fg)] tabular-nums">
              {currentCpu !== null ? (
                <>
                  <span>{currentCpu.toFixed(1)}</span>
                  <span className="text-xs font-medium text-[var(--ds-fg-3)]">%</span>
                </>
              ) : (
                <span>—</span>
              )}
            </div>
            <div className="mt-1.5 truncate text-2xs text-[var(--ds-fg-3)] tabular-nums">
              {isRunning
                ? t('monitor.cpuPeakProcs', {
                    peak: (peakCpu ?? 0).toFixed(1),
                    procs: snapshot?.process_count ?? monitor?.processes.length ?? 0,
                  })
                : t('monitor.sampleAfterStart')}
            </div>
          </div>

          <div className="min-w-0 rounded-lg border border-[var(--ds-hairline)] bg-[var(--ds-surface-raised)] p-4 shadow-[var(--ds-card-shadow)]">
            <div className="flex items-center justify-between gap-2 text-xs font-medium text-[var(--ds-fg-2)]">
              <span>{t('monitor.kpiLogHealth')}</span>
              <Terminal className="h-3.5 w-3.5 shrink-0 text-[var(--ds-fg-3)]" />
            </div>
            <div className="mt-2 flex items-baseline gap-1.5">
              <span className="font-mono-code text-xl font-semibold leading-7 tracking-tight text-[var(--ds-fg)] tabular-nums">
                {logStats.total}
              </span>
              <span className="text-xs font-medium text-[var(--ds-fg-3)]">
                {t('monitor.linesUnit')}
              </span>
            </div>
            <div className="mt-1.5 flex items-center gap-1.5">
              <button
                type="button"
                onClick={() => onJumpToLogs('error')}
                className={`rounded-sm px-1.5 py-[1px] font-mono-code text-2xs font-medium transition-opacity hover:opacity-80 cursor-pointer ${
                  logStats.error_count > 0
                    ? 'bg-[var(--ds-danger-soft)] text-[var(--ds-danger-text)]'
                    : 'bg-[var(--ds-surface)] text-[var(--ds-fg-3)]'
                }`}
              >
                ERR {logStats.error_count}
              </button>
              <button
                type="button"
                onClick={() => onJumpToLogs('warn')}
                className={`rounded-sm px-1.5 py-[1px] font-mono-code text-2xs font-medium transition-opacity hover:opacity-80 cursor-pointer ${
                  logStats.warn_count > 0
                    ? 'bg-[var(--ds-warn-soft)] text-[var(--ds-warn-text)]'
                    : 'bg-[var(--ds-surface)] text-[var(--ds-fg-3)]'
                }`}
              >
                WARN {logStats.warn_count}
              </button>
            </div>
          </div>
        </div>

        <HealthHistory
          key={snapshot?.started_at}
          history={monitor?.snapshot.started_at === snapshot?.started_at ? monitor?.health_history ?? [] : []}
          current={snapshot?.health}
          running={isRunning}
        />

        {/* Merged Empty State when stopped without historical samples; Dual Charts otherwise */}
        {showMergedStoppedState ? (
          <section className="flex flex-col items-center justify-center rounded-lg border border-[var(--ds-hairline)] bg-[var(--ds-surface-raised)] px-6 py-9 text-center shadow-[var(--ds-card-shadow)]">
            <div className="flex h-10 w-10 items-center justify-center rounded-lg bg-[var(--ds-surface)] text-[var(--ds-fg-2)] ring-1 ring-inset ring-[var(--ds-hairline-strong)]">
              <Activity className="h-4 w-4" />
            </div>
            <h3 className="mt-3 text-sm font-semibold text-[var(--ds-fg)]">
              {isCrashed ? t('monitor.emptyCrashedTitle') : t('monitor.emptyStoppedTitle')}
            </h3>
            <p className="mt-1 max-w-lg text-xs text-[var(--ds-fg-3)]">
              {isCrashed
                ? t('monitor.emptyCrashedDesc', { name: service.name })
                : t('monitor.emptyStoppedDesc', { name: service.name })}
            </p>
            <div className="mt-4 flex flex-wrap items-center justify-center gap-2">
              <Button size="sm" variant="success" onClick={onStart}>
                <Play className="h-3.5 w-3.5 fill-current" />
                {isCrashed ? t('monitor.restartBtn') : t('monitor.startBtn')}
              </Button>
              {(isCrashed || logStats.total > 0) && (
                <Button
                  size="sm"
                  variant="secondary"
                  onClick={() => onJumpToLogs(logStats.error_count > 0 ? 'error' : 'all')}
                >
                  <Terminal className="h-3.5 w-3.5" />
                  {t('monitor.viewLogsBtn')}
                </Button>
              )}
            </div>
            {metaSummary && (
              <div className="mt-3 font-mono-code text-2xs text-[var(--ds-fg-3)]">
                {metaSummary}
              </div>
            )}
          </section>
        ) : (
          <div className="grid grid-cols-1 gap-4 @2xl:grid-cols-2">
            <TelemetryAreaChart
              title={t('monitor.memChartTitle')}
              unit="MB"
              colorVar="var(--ds-accent)"
              points={chartPoints}
              accessor={(p) => p.memory_mb}
              stops={MEM_STOPS}
              fallbackValueLabel={currentMem !== null ? `${currentMem.toFixed(1)} MB` : '—'}
              subLabel={t('monitor.memChartSub')}
              emptyHint={t('monitor.memChartWait')}
              isHistorical={!isRunning}
            />
            <TelemetryAreaChart
              title={t('monitor.cpuChartTitle')}
              unit="%"
              colorVar="var(--ds-chart-cpu)"
              points={chartPoints}
              accessor={(p) => p.cpu_percent}
              stops={CPU_STOPS}
              fallbackValueLabel={currentCpu !== null ? `${currentCpu.toFixed(1)}%` : '—'}
              subLabel={t('monitor.cpuChartSub')}
              emptyHint={t('monitor.cpuChartWait')}
              isHistorical={!isRunning}
            />
          </div>
        )}

        {/* Bottom 2-Column Flush Details */}
        <div className="grid grid-cols-1 items-start gap-4 @2xl:grid-cols-2">
          {/* Process tree breakdown */}
          <section className="overflow-hidden rounded-lg border border-[var(--ds-hairline)] bg-[var(--ds-surface-raised)] shadow-[var(--ds-card-shadow)]">
            <div className="flex items-center justify-between border-b border-[var(--ds-hairline)] px-3.5 py-2.5">
              <div className="flex items-center gap-1.5">
                <Cpu className="h-3.5 w-3.5 text-[var(--ds-fg-2)]" />
                <span className="text-xs font-semibold text-[var(--ds-fg)]">
                  {t('monitor.procTreeTitle')}
                </span>
                <span className="text-2xs text-[var(--ds-fg-3)] tabular-nums">
                  ({monitor?.processes.length ?? 0})
                </span>
              </div>
              <Button size="xs" variant="ghost" disabled={loading} onClick={loadMonitor}>
                <RefreshCw className={`h-3 w-3 ${loading ? 'animate-spin' : ''}`} />
                {t('common.refresh')}
              </Button>
            </div>

            {monitor && monitor.processes.length > 0 ? (
              <div className="divide-y divide-[var(--ds-hairline)]">
                {monitor.processes.map((proc) => {
                  const share =
                    totalProcMem > 0 ? Math.min(100, (proc.memory_mb / totalProcMem) * 100) : 0;
                  return (
                    <div key={proc.pid} className="px-3.5 py-2.5">
                      <div className="flex items-center justify-between gap-2 text-xs">
                        <div className="flex min-w-0 items-center gap-2">
                          <span className="truncate font-mono-code font-medium text-[var(--ds-fg)]">
                            {proc.name}
                          </span>
                          {proc.is_root && <Tag tone="accent">{t('monitor.launcherTag')}</Tag>}
                          <span className="font-mono-code text-2xs text-[var(--ds-fg-3)] tabular-nums">
                            PID {proc.pid}
                          </span>
                        </div>
                        <span className="shrink-0 font-mono-code text-xs font-medium text-[var(--ds-fg)] tabular-nums">
                          {proc.memory_mb.toFixed(1)} MB
                        </span>
                      </div>
                      <div className="mt-1.5 h-[3px] w-full overflow-hidden rounded-full bg-[var(--ds-hairline)]">
                        <div
                          style={{ width: `${Math.max(3, share)}%` }}
                          className="h-full rounded-full bg-[var(--ds-accent)]/75 transition-[width] duration-300"
                        />
                      </div>
                    </div>
                  );
                })}
              </div>
            ) : (
              <div className="px-4 py-5 text-xs text-[var(--ds-fg-3)]">
                {isRunning ? t('monitor.procCollecting') : t('monitor.procEmpty')}
              </div>
            )}
          </section>

          {/* Listening Ports & Conflict Radar */}
          <section className="overflow-hidden rounded-lg border border-[var(--ds-hairline)] bg-[var(--ds-surface-raised)] shadow-[var(--ds-card-shadow)]">
            <div className="flex items-center justify-between border-b border-[var(--ds-hairline)] px-3.5 py-2.5">
              <div className="flex items-center gap-1.5">
                <Network className="h-3.5 w-3.5 text-[var(--ds-fg-2)]" />
                <span className="text-xs font-semibold text-[var(--ds-fg)]">
                  {t('monitor.portSectionTitle')}
                </span>
              </div>
              {service.expected_port && (
                <span className="font-mono-code text-2xs text-[var(--ds-fg-3)]">
                  {t('monitor.expectedPort', { port: service.expected_port })}
                </span>
              )}
            </div>

            {monitor && monitor.ports.length > 0 ? (
              <div className="divide-y divide-[var(--ds-hairline)]">
                {monitor.ports.map((entry: PortEntry) => {
                  const isMine = entry.managed_service_id === service.id;
                  const isConflict = !isMine && service.expected_port === entry.port;
                  return (
                    <div
                      key={`${entry.pid}-${entry.port}-${entry.local_addr}`}
                      className={`flex items-center justify-between gap-2.5 px-3.5 py-2.5 ${
                        isConflict ? 'bg-[var(--ds-danger-soft)]/40' : ''
                      }`}
                    >
                      <div className="min-w-0">
                        <div className="flex items-center gap-2">
                          <span className="font-mono-code text-sm font-semibold text-[var(--ds-fg)]">
                            :{entry.port}
                          </span>
                          {isMine ? (
                            <Tag tone="ok">{t('monitor.thisServiceTag')}</Tag>
                          ) : isConflict ? (
                            <Tag tone="danger">
                              <AlertTriangle className="h-2.5 w-2.5" />
                              {t('monitor.conflictTag')}
                            </Tag>
                          ) : (
                            <Tag tone="neutral">{t('monitor.listeningTag')}</Tag>
                          )}
                        </div>
                        <div className="mt-0.5 truncate font-mono-code text-2xs text-[var(--ds-fg-3)]">
                          {entry.local_addr} · {entry.process_name} (PID {entry.pid})
                        </div>
                      </div>

                      <div className="flex shrink-0 items-center gap-1.5">
                        {isMine && (
                          <Button
                            size="xs"
                            variant="ghost"
                            onClick={() => openExternalUrl(`http://localhost:${entry.port}`)}
                          >
                            <ExternalLink className="h-3 w-3" />
                            {t('common.open')}
                          </Button>
                        )}
                        {isConflict && !entry.is_self && (
                          <Button
                            size="xs"
                            variant="danger"
                            disabled={killingPid === entry.pid}
                            onClick={() => handleKillConflict(entry.pid, entry.port)}
                          >
                            <Skull className="h-3 w-3" />
                            {killingPid === entry.pid
                              ? t('monitor.releasing')
                              : t('monitor.releasePort')}
                          </Button>
                        )}
                      </div>
                    </div>
                  );
                })}
              </div>
            ) : (
              <div className="px-4 py-5 text-xs text-[var(--ds-fg-3)]">
                {isRunning && service.expected_port
                  ? t('monitor.waitingPort', { port: service.expected_port })
                  : service.expected_port
                    ? t('monitor.portFree', { port: service.expected_port })
                    : t('monitor.noExpectedPort')}
              </div>
            )}
          </section>
        </div>
      </div>
    </div>
  );
}

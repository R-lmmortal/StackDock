import React from 'react';
import { ChevronRight } from 'lucide-react';
import { api, type Service, type ServiceRuntimeSnapshot, type ServiceTelemetryPoint } from '../api';
import {
  computeNiceCeiling,
  CPU_STOPS,
  formatClock,
  MEM_STOPS,
  mergeTelemetry,
  useElementWidth,
} from '../utils/telemetry';
import { ServiceIconBadge } from './UiPrimitives';
import { useI18n } from '../i18n';

const HEIGHT = 36;
const PAD_Y = 4;

const readMemory = (p: ServiceTelemetryPoint) => p.memory_mb;
const readCpu = (p: ServiceTelemetryPoint) => p.cpu_percent;
const formatMemory = (v: number) => `${v >= 100 ? Math.round(v) : v.toFixed(1)} MB`;
const formatCpu = (v: number) => `${v.toFixed(1)}%`;

function Sparkline({
  points,
  accessor,
  stops,
  label,
  hoverIdx,
  onHover,
}: {
  points: ServiceTelemetryPoint[];
  accessor: (p: ServiceTelemetryPoint) => number;
  stops: number[];
  label: string;
  hoverIdx: number | null;
  onHover: (idx: number | null) => void;
}) {
  const [ref, width] = useElementWidth(160);
  const yMax = computeNiceCeiling(Math.max(...points.map(accessor)), stops);
  const innerW = width - 8;
  const coords = points.map((p, i) => ({
    x: 4 + (i / (points.length - 1)) * innerW,
    y: HEIGHT - PAD_Y - (accessor(p) / yMax) * (HEIGHT - PAD_Y * 2),
  }));
  const line = coords
    .map((c, i) => `${i === 0 ? 'M' : 'L'}${c.x.toFixed(1)} ${c.y.toFixed(1)}`)
    .join(' ');
  const base = HEIGHT - PAD_Y;
  const last = coords[coords.length - 1];
  const active = hoverIdx !== null ? coords[hoverIdx] : undefined;
  const marker = active ?? last;

  return (
    <div ref={ref} className="min-w-0 flex-1">
      <svg
        role="img"
        aria-label={label}
        width={width}
        height={HEIGHT}
        onMouseMove={(e) => {
          const x = e.clientX - e.currentTarget.getBoundingClientRect().left;
          const idx = Math.round(((x - 4) / innerW) * (points.length - 1));
          onHover(Math.min(points.length - 1, Math.max(0, idx)));
        }}
        onMouseLeave={() => onHover(null)}
        className="block"
      >
        <line x1={4} x2={width - 4} y1={base} y2={base} stroke="var(--ds-hairline-strong)" />
        <path
          d={`${line} L${last.x.toFixed(1)} ${base} L${coords[0].x.toFixed(1)} ${base} Z`}
          fill="var(--ds-accent)"
          fillOpacity="0.1"
        />
        <path
          d={line}
          fill="none"
          stroke="var(--ds-accent)"
          strokeWidth="1.75"
          strokeLinejoin="round"
          strokeLinecap="round"
        />
        {active && (
          <line
            x1={active.x}
            x2={active.x}
            y1={0}
            y2={base}
            stroke="var(--ds-fg-3)"
            strokeOpacity="0.6"
          />
        )}
        <circle
          cx={marker.x}
          cy={marker.y}
          r="3"
          fill="var(--ds-accent)"
          stroke="var(--ds-canvas)"
          strokeWidth="1.5"
        />
      </svg>
    </div>
  );
}

/** Memory and CPU over the last three minutes for one running service. */
export function ResourceTrendCard({
  service,
  snapshot,
  live,
  onOpen,
}: {
  service: Service;
  snapshot: ServiceRuntimeSnapshot;
  live: ServiceTelemetryPoint[];
  onOpen: () => void;
}) {
  const { t } = useI18n();
  const [history, setHistory] = React.useState<ServiceTelemetryPoint[]>([]);
  const [hoverIdx, setHoverIdx] = React.useState<number | null>(null);

  // Live points only cover the time since this window loaded; fill in what came before.
  React.useEffect(() => {
    let cancelled = false;
    api
      .getServiceMonitor(service.id)
      .then((data) => {
        if (!cancelled) setHistory(data.history);
      })
      .catch(() => {
        // Live points still draw the chart.
      });
    return () => {
      cancelled = true;
    };
  }, [service.id]);

  const points = React.useMemo(() => mergeTelemetry(history, live), [history, live]);
  // The window slides while hovering, so the index may outlive its point.
  const activeIdx = hoverIdx !== null && hoverIdx < points.length ? hoverIdx : null;
  const shown = points[activeIdx ?? points.length - 1];

  const rows = [
    { key: 'mem', label: t('overview.trendMem'), accessor: readMemory, format: formatMemory, stops: MEM_STOPS, now: snapshot.memory_mb },
    { key: 'cpu', label: t('overview.trendCpu'), accessor: readCpu, format: formatCpu, stops: CPU_STOPS, now: snapshot.cpu_percent },
  ];

  return (
    <div className="shadow-[var(--ds-card-shadow)] overflow-hidden rounded-xl border border-[var(--ds-hairline)] bg-[var(--ds-card-bg)]">
      <button
        type="button"
        onClick={onOpen}
        className="group flex w-full items-center justify-between gap-2 border-b border-[var(--ds-hairline)] px-3.5 py-2.5 text-left -outline-offset-2 transition-colors [@media(hover:hover)]:hover:bg-[var(--ds-hover)] cursor-pointer"
      >
        <span className="flex min-w-0 items-center gap-2.5">
          <ServiceIconBadge kind={service.kind} status={snapshot.status} size="sm" />
          <span className="truncate text-sm font-medium text-[var(--ds-fg)]">{service.name}</span>
        </span>
        <span className="flex shrink-0 items-center gap-1.5 text-2xs tabular-nums text-[var(--ds-fg-3)]">
          {activeIdx !== null && <span className="font-mono-code">{formatClock(shown.ts)}</span>}
          <ChevronRight className="h-3.5 w-3.5" />
        </span>
      </button>
      <div className="space-y-2 px-3.5 py-3">
        {rows.map((row) => {
          const value = shown ? row.accessor(shown) : row.now;
          const text = value === null || value === undefined ? '—' : row.format(value);
          return (
            <div key={row.key} className="flex items-center gap-3">
              <div className="w-[4.8em] shrink-0 text-sm">
                <div className="text-2xs text-[var(--ds-fg-3)]">{row.label}</div>
                <div className="whitespace-nowrap font-mono-code text-sm font-medium tabular-nums text-[var(--ds-fg)]">
                  {text}
                </div>
              </div>
              {points.length >= 2 ? (
                <Sparkline
                  points={points}
                  accessor={row.accessor}
                  stops={row.stops}
                  label={t('overview.trendAria', { name: service.name, metric: row.label, value: text })}
                  hoverIdx={activeIdx}
                  onHover={setHoverIdx}
                />
              ) : (
                <div className="flex h-9 flex-1 items-center text-2xs text-[var(--ds-fg-3)]">
                  {t('overview.trendSampling')}
                </div>
              )}
            </div>
          );
        })}
      </div>
    </div>
  );
}

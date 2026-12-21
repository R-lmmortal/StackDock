/** Tiered module topology graph with dependency edges. */
import React from 'react';
import { ArrowRight, FolderOpen } from 'lucide-react';
import { type ModuleEdge, type ModuleNode } from '../../api';
import { Button } from '../UiPrimitives';
import { useI18n, type MessageKey } from '../../i18n';
import { roleTone } from './format';

const TIER_ORDER: Array<{ key: string; labelKey: MessageKey; roles: string[] }> = [
  { key: 'frontend', labelKey: 'svcOverview.tierFrontend', roles: ['frontend'] },
  { key: 'entry', labelKey: 'svcOverview.tierEntry', roles: ['entry'] },
  { key: 'adapter', labelKey: 'svcOverview.tierAdapter', roles: ['adapter'] },
  { key: 'app_domain', labelKey: 'svcOverview.tierAppDomain', roles: ['app', 'domain'] },
  { key: 'infra', labelKey: 'svcOverview.tierInfra', roles: ['infrastructure'] },
  { key: 'common', labelKey: 'svcOverview.tierCommon', roles: ['client', 'common', 'module'] },
];

interface EdgePath {
  id: string;
  from: string;
  to: string;
  scope: string;
  d: string;
}

export function ComponentTopologyGraph({
  modules,
  edges,
  onOpenDir,
}: {
  modules: ModuleNode[];
  edges: ModuleEdge[];
  onOpenDir: (path: string) => void;
}) {
  const { t: tr } = useI18n();
  const canvasRef = React.useRef<HTMLDivElement | null>(null);
  const nodeRefs = React.useRef<Map<string, HTMLButtonElement>>(new Map());
  const [activeId, setActiveId] = React.useState<string | null>(null);
  const [hoveredId, setHoveredId] = React.useState<string | null>(null);
  const [paths, setPaths] = React.useState<EdgePath[]>([]);
  const [svgBox, setSvgBox] = React.useState({ w: 0, h: 0 });

  const focusId = hoveredId ?? activeId;

  const tiers = React.useMemo(() => {
    return TIER_ORDER.map((t) => ({
      ...t,
      items: modules.filter((m) => t.roles.includes(m.role)),
    })).filter((t) => t.items.length > 0);
  }, [modules]);

  const colIndexByMod = React.useMemo(() => {
    const map = new Map<string, number>();
    tiers.forEach((tier, idx) => {
      tier.items.forEach((m) => map.set(m.id, idx));
    });
    return map;
  }, [tiers]);

  const recomputePaths = React.useCallback(() => {
    const container = canvasRef.current;
    if (!container) return;
    const cRect = container.getBoundingClientRect();
    if (cRect.width === 0 || cRect.height === 0) return;

    // Pre-calculate top & bottom skip-lane slots so multi-hop arcs never collide
    const topSkipEdges: string[] = [];
    const bottomSkipEdges: string[] = [];
    for (const e of edges) {
      const fc = colIndexByMod.get(e.from);
      const tc = colIndexByMod.get(e.to);
      if (fc !== undefined && tc !== undefined && Math.abs(tc - fc) >= 2) {
        if ((topSkipEdges.length + bottomSkipEdges.length) % 2 === 0) {
          topSkipEdges.push(`${e.from}->${e.to}`);
        } else {
          bottomSkipEdges.push(`${e.from}->${e.to}`);
        }
      }
    }

    const nextPaths: EdgePath[] = [];
    for (const edge of edges) {
      const fromEl = nodeRefs.current.get(edge.from);
      const toEl = nodeRefs.current.get(edge.to);
      if (!fromEl || !toEl) continue;

      const fRect = fromEl.getBoundingClientRect();
      const tRect = toEl.getBoundingClientRect();
      const fCol = colIndexByMod.get(edge.from) ?? 0;
      const tCol = colIndexByMod.get(edge.to) ?? 0;
      const colSpan = Math.abs(tCol - fCol);
      const edgeKey = `${edge.from}->${edge.to}`;

      let d: string;
      if (colSpan === 0) {
        // Same column vertical dependency: curve gracefully along right side
        const x = fRect.right - cRect.left;
        const fy = fRect.top - cRect.top + fRect.height / 2;
        const ty = tRect.top - cRect.top + tRect.height / 2;
        const bulge = x + 18;
        d = `M ${x.toFixed(1)} ${fy.toFixed(1)} C ${bulge.toFixed(1)} ${fy.toFixed(1)}, ${bulge.toFixed(1)} ${ty.toFixed(1)}, ${x.toFixed(1)} ${ty.toFixed(1)}`;
      } else if (colSpan === 1) {
        // Adjacent columns: direct left-to-right smooth S-curve
        const goingRight = fCol < tCol;
        const startX = goingRight ? fRect.right - cRect.left : fRect.left - cRect.left;
        const endX = goingRight ? tRect.left - cRect.left : tRect.right - cRect.left;
        const fy = fRect.top - cRect.top + fRect.height / 2;
        const ty = tRect.top - cRect.top + tRect.height / 2;
        const dx = Math.max(18, Math.abs(endX - startX) * 0.48);
        const cx1 = goingRight ? startX + dx : startX - dx;
        const cx2 = goingRight ? endX - dx : endX + dx;
        d = `M ${startX.toFixed(1)} ${fy.toFixed(1)} C ${cx1.toFixed(1)} ${fy.toFixed(1)}, ${cx2.toFixed(1)} ${ty.toFixed(1)}, ${endX.toFixed(1)} ${ty.toFixed(1)}`;
      } else {
        // Skip-layer dependency (e.g. start -> demo-app, start -> demo-infrastructure):
        // Route cleanly through dedicated upper or lower arc lane so every single edge is unmistakable!
        const topIdx = topSkipEdges.indexOf(edgeKey);
        const useTop = topIdx !== -1;
        const laneRank = useTop ? topIdx : Math.max(0, bottomSkipEdges.indexOf(edgeKey));
        const fx = fRect.left - cRect.left + fRect.width * (useTop ? 0.62 : 0.38);
        const tx = tRect.left - cRect.left + tRect.width * 0.5;
        const startY = useTop ? fRect.top - cRect.top : fRect.bottom - cRect.top;
        const endY = useTop ? tRect.top - cRect.top : tRect.bottom - cRect.top;
        const arcLift = 20 + laneRank * 13 + (colSpan - 2) * 8;
        const ctrlY = useTop
          ? Math.max(8, Math.min(startY, endY) - arcLift)
          : Math.min(cRect.height - 6, Math.max(startY, endY) + arcLift);
        d = `M ${fx.toFixed(1)} ${startY.toFixed(1)} C ${fx.toFixed(1)} ${ctrlY.toFixed(1)}, ${tx.toFixed(1)} ${ctrlY.toFixed(1)}, ${tx.toFixed(1)} ${endY.toFixed(1)}`;
      }

      nextPaths.push({
        id: edgeKey,
        from: edge.from,
        to: edge.to,
        scope: edge.scope,
        d,
      });
    }

    setSvgBox({ w: Math.ceil(cRect.width), h: Math.ceil(cRect.height) });
    setPaths(nextPaths);
  }, [edges, colIndexByMod]);

  React.useLayoutEffect(() => {
    recomputePaths();
    const container = canvasRef.current;
    if (!container || typeof ResizeObserver === 'undefined') return;
    const ro = new ResizeObserver(() => recomputePaths());
    ro.observe(container);
    return () => ro.disconnect();
  }, [recomputePaths, tiers]);

  const focusedNode = React.useMemo(
    () =>
      modules.find((m) => m.id === focusId) ??
      modules.find((m) => m.is_current) ??
      modules[0] ??
      null,
    [modules, focusId],
  );

  const outgoingSet = React.useMemo(() => {
    const s = new Set<string>();
    if (!focusId) return s;
    for (const e of edges) {
      if (e.from === focusId) s.add(e.to);
    }
    return s;
  }, [edges, focusId]);

  const incomingSet = React.useMemo(() => {
    const s = new Set<string>();
    if (!focusId) return s;
    for (const e of edges) {
      if (e.to === focusId) s.add(e.from);
    }
    return s;
  }, [edges, focusId]);

  const moduleMap = React.useMemo(() => {
    const m = new Map<string, ModuleNode>();
    for (const node of modules) m.set(node.id, node);
    return m;
  }, [modules]);

  const hasSkipEdges = React.useMemo(
    () =>
      edges.some((e) => {
        const fc = colIndexByMod.get(e.from);
        const tc = colIndexByMod.get(e.to);
        return fc !== undefined && tc !== undefined && Math.abs(tc - fc) >= 2;
      }),
    [edges, colIndexByMod],
  );

  if (modules.length === 0) {
    return (
      <div className="rounded-lg border border-dashed border-[var(--ds-hairline-strong)] bg-[var(--ds-surface)]/35 px-4 py-5 text-center text-xs text-[var(--ds-fg-3)]">
        {tr('svcOverview.noGraph')}
      </div>
    );
  }

  return (
    <div className="overflow-hidden rounded-lg border border-[var(--ds-hairline)] bg-[var(--ds-rail)]/55">
      {/* Horizontal layered flow canvas */}
      <div className="overflow-x-auto">
        <div
          ref={canvasRef}
          style={{ '--tiers': tiers.length } as React.CSSProperties}
          className={`module-canvas relative ${hasSkipEdges ? 'pt-6 pb-8' : 'py-5'}`}
        >
          {svgBox.w > 0 && paths.length > 0 && (
            <svg
              aria-hidden
              width={svgBox.w}
              height={svgBox.h}
              className="pointer-events-none absolute inset-0 z-0"
            >
              <defs>
                <marker
                  id="sd-arrow-muted"
                  viewBox="0 0 8 8"
                  refX="6.5"
                  refY="4"
                  markerWidth="5"
                  markerHeight="5"
                  orient="auto"
                >
                  <path d="M 0 1 L 7 4 L 0 7 z" fill="var(--ds-fg-3)" fillOpacity="0.5" />
                </marker>
                <marker
                  id="sd-arrow-out"
                  viewBox="0 0 8 8"
                  refX="6.5"
                  refY="4"
                  markerWidth="5.5"
                  markerHeight="5.5"
                  orient="auto"
                >
                  <path d="M 0 1 L 7 4 L 0 7 z" fill="var(--ds-accent)" />
                </marker>
                <marker
                  id="sd-arrow-in"
                  viewBox="0 0 8 8"
                  refX="6.5"
                  refY="4"
                  markerWidth="5.5"
                  markerHeight="5.5"
                  orient="auto"
                >
                  <path d="M 0 1 L 7 4 L 0 7 z" fill="var(--ds-ok)" />
                </marker>
              </defs>
              {paths.map((line) => {
                const isOut = focusId !== null && line.from === focusId;
                const isIn = focusId !== null && line.to === focusId;
                const dimmed = focusId !== null && !isOut && !isIn;
                const stroke = isOut
                  ? 'var(--ds-accent)'
                  : isIn
                    ? 'var(--ds-ok)'
                    : 'var(--ds-fg-3)';
                const markerEnd = isOut
                  ? 'url(#sd-arrow-out)'
                  : isIn
                    ? 'url(#sd-arrow-in)'
                    : 'url(#sd-arrow-muted)';
                return (
                  <path
                    key={line.id}
                    d={line.d}
                    fill="none"
                    stroke={stroke}
                    strokeWidth={isOut || isIn ? 1.65 : 1.15}
                    strokeOpacity={dimmed ? 0.14 : isOut || isIn ? 0.92 : 0.38}
                    strokeDasharray={
                      line.scope === 'proxy' ? '4 3' : line.scope === 'runtime' ? '2 2' : undefined
                    }
                    markerEnd={markerEnd}
                    className="transition-[stroke-opacity,stroke-width] duration-150"
                  />
                );
              })}
            </svg>
          )}

          <div
            style={{
              // Capped so a lone module does not stretch into a full-width bar.
              gridTemplateColumns: `repeat(${tiers.length}, minmax(0, 280px))`,
            }}
            className="module-grid relative z-10 grid items-center gap-y-3"
          >
            {tiers.map((tier) => (
              <div key={tier.key} className="flex min-w-0 flex-col gap-5">
                <div className="px-0.5 text-2xs font-medium tracking-wide text-[var(--ds-fg-3)]">
                  {tr(tier.labelKey)}
                </div>
                <div className="flex flex-col gap-2">
                  {tier.items.map((mod) => {
                    const tone = roleTone(mod.role, mod.is_current);
                    const isFocused = focusId === mod.id;
                    const isOutTarget = outgoingSet.has(mod.id);
                    const isInSource = incomingSet.has(mod.id);
                    const dimmed =
                      focusId !== null && !isFocused && !isOutTarget && !isInSource;

                    return (
                      <button
                        key={mod.id}
                        ref={(el) => {
                          if (el) nodeRefs.current.set(mod.id, el);
                          else nodeRefs.current.delete(mod.id);
                        }}
                        type="button"
                        onMouseEnter={() => setHoveredId(mod.id)}
                        onMouseLeave={() => setHoveredId(null)}
                        onClick={() => setActiveId((prev) => (prev === mod.id ? null : mod.id))}
                        className={`group relative flex w-full flex-col rounded-md border px-2.5 py-2 text-left transition-[opacity,border-color,background-color] duration-150 active:scale-[0.98] cursor-pointer ${
                          isFocused
                            ? 'border-[var(--ds-accent)] bg-[var(--ds-surface-raised)] ring-2 ring-[var(--ds-accent-soft)]'
                            : isOutTarget
                              ? 'border-[var(--ds-accent)]/60 bg-[var(--ds-surface-raised)]'
                              : isInSource
                                ? 'border-[var(--ds-ok)]/60 bg-[var(--ds-surface-raised)]'
                                : tone.border
                        } ${dimmed ? 'opacity-40' : 'opacity-100'}`}
                      >
                        <div className="module-title flex w-full min-w-0 items-center justify-between gap-1">
                          <span className="flex min-w-0 items-center gap-1.5">
                            <span className={`h-1.5 w-1.5 shrink-0 rounded-full ${tone.dot}`} />
                            <span
                              title={mod.name}
                              className="truncate font-mono-code text-2xs font-semibold text-[var(--ds-fg)]"
                            >
                              {mod.name}
                            </span>
                          </span>
                          {mod.modified_after_start ? (
                            <span
                              title={tr('svcOverview.modChangedTitle')}
                              className="shrink-0 rounded-sm bg-[var(--ds-warn-soft)] px-1 py-[1px] text-2xs font-medium text-[var(--ds-warn-text)]"
                            >
                              {tr('svcOverview.modChanged')}
                            </span>
                          ) : mod.is_current ? (
                            <span className="module-current shrink-0 rounded-sm bg-[var(--ds-accent-soft)] px-1 py-[1px] text-2xs font-medium text-[var(--ds-accent-text)]">
                              {tr('svcOverview.modCurrent')}
                            </span>
                          ) : null}
                        </div>

                        <div className="mt-1 flex w-full items-center justify-between gap-1.5 text-2xs text-[var(--ds-fg-3)]">
                          <span className="truncate">{mod.role_label}</span>
                          {mod.source_files > 0 && (
                            <span className="shrink-0 tabular-nums font-mono-code text-2xs">
                              {mod.source_files}
                            </span>
                          )}
                        </div>
                      </button>
                    );
                  })}
                </div>
              </div>
            ))}
          </div>
        </div>
      </div>
      {/* Integrated flush dependency footer strip */}
      {focusedNode && (
        <div className="flex flex-wrap items-center justify-between gap-2 border-t border-[var(--ds-hairline)] bg-[var(--ds-surface)]/55 px-3.5 py-2 text-xs">
          <div className="flex min-w-0 flex-wrap items-center gap-2">
            <span className="font-mono-code font-semibold text-[var(--ds-fg)]">
              {focusedNode.name}
            </span>
            <span className="font-mono-code text-2xs text-[var(--ds-fg-3)]">
              ./{focusedNode.rel_path || '.'}
            </span>
            {focusedNode.depends_on.length > 0 && (
              <span className="flex flex-wrap items-center gap-1 text-[var(--ds-fg-2)]">
                <ArrowRight className="h-3 w-3 text-[var(--ds-accent-text)]" />
                {focusedNode.depends_on.map((depId) => (
                  <span
                    key={depId}
                    className="rounded-sm bg-[var(--ds-accent-soft)] px-1.5 py-[1px] font-mono-code text-2xs text-[var(--ds-accent-text)]"
                  >
                    {moduleMap.get(depId)?.name ?? depId}
                  </span>
                ))}
              </span>
            )}
            {(() => {
              const callers = edges
                .filter((e) => e.to === focusedNode.id)
                .map((e) => moduleMap.get(e.from)?.name ?? e.from);
              if (callers.length === 0) return null;
              return (
                <span className="flex flex-wrap items-center gap-1 text-[var(--ds-fg-2)]">
                  <span className="text-2xs text-[var(--ds-fg-3)]">
                    {tr('svcOverview.referencedBy')}
                  </span>
                  {callers.map((c) => (
                    <span
                      key={c}
                      className="rounded-sm bg-[var(--ds-ok-soft)] px-1.5 py-[1px] font-mono-code text-2xs text-[var(--ds-ok-text)]"
                    >
                      {c}
                    </span>
                  ))}
                </span>
              );
            })()}
          </div>
          <Button
            size="xs"
            variant="ghost"
            onClick={() => onOpenDir(focusedNode.abs_path)}
            title={tr('svcOverview.openModDirTitle')}
          >
            <FolderOpen className="h-3 w-3" />
            {tr('common.openDir')}
          </Button>
        </div>
      )}
    </div>
  );
}

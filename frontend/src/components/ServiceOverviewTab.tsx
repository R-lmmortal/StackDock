import React from 'react';
import {
  AlertTriangle,
  ArrowRight,
  Box,
  ChevronDown,
  ChevronRight,
  Cpu,
  Database,
  ExternalLink,
  FileCode2,
  Folder,
  FolderOpen,
  GitBranch,
  Globe,
  Hammer,
  HardDrive,
  Layers,
  MessageSquare,
  Package,
  Play,
  Radio,
  RefreshCw,
  Search,
  Server,
  Shield,
  Sparkles,
  Terminal,
  Zap,
} from 'lucide-react';
import {
  api,
  openExternalUrl,
  type BuildAction,
  type DirectoryNode,
  type ExternalComponent,
  type LogEntry,
  type ModuleEdge,
  type ModuleNode,
  type Service,
  type ServiceArchitecture,
  type ServiceRuntimeSnapshot,
} from '../api';
import { Button, CopyButton, Tag } from './UiPrimitives';
import { AnsiLine } from '../utils/ansi';
import { t, useI18n, type Locale, type MessageKey } from '../i18n';

function formatRelativeTime(iso: string | null | undefined): string {
  if (!iso) return '—';
  const ts = Date.parse(iso);
  if (Number.isNaN(ts)) return '—';
  const diffSec = Math.max(0, Math.floor((Date.now() - ts) / 1000));
  if (diffSec < 10) return t('time.justNow');
  if (diffSec < 60) return t('time.secondsAgo', { n: diffSec });
  const min = Math.floor(diffSec / 60);
  if (min < 60) return t('time.minutesAgo', { n: min });
  const hr = Math.floor(min / 60);
  if (hr < 24) return t('time.hoursAgo', { n: hr });
  return t('time.daysAgo', { n: Math.floor(hr / 24) });
}

function shortenArchitectureLabel(pattern: string): string {
  return pattern
    .replace('多模块分层架构', '分层架构')
    .replace('多模块后端架构', '多模块')
    .replace('前端工程', '前端')
    .replace('Multi-Module Layered', 'Layered')
    .replace('Multi-Module Backend', 'Multi-Module')
    .replace('Multi-Module Architecture', 'Layered')
    .replace('Single-Module Service', 'Single-Module');
}

function shortenBuildToolLabel(label: string, locale: Locale): string {
  if (locale === 'en') {
    return label
      .replace('Multi-Project (Wrapper)', 'Multi-Module · Wrapper')
      .replace('Multi-Module (Wrapper)', 'Multi-Module · Wrapper');
  }
  return label
    .replace('Multi-Project (Wrapper)', '多模块 · Wrapper')
    .replace('Multi-Module (Wrapper)', '多模块 · Wrapper')
    .replace('Multi-Project', '多模块')
    .replace('Multi-Module', '多模块');
}

function roleTone(role: string, isCurrent: boolean): { dot: string; border: string } {
  if (isCurrent) {
    return {
      dot: 'bg-[var(--ds-accent)]',
      border: 'border-[var(--ds-accent)]/55 bg-[var(--ds-surface-raised)]',
    };
  }
  switch (role) {
    case 'frontend':
      return {
        dot: 'bg-[var(--ds-ok)]',
        border: 'border-[var(--ds-hairline-strong)] bg-[var(--ds-canvas)]',
      };
    case 'entry':
      return {
        dot: 'bg-[var(--ds-accent)]',
        border: 'border-[var(--ds-hairline-strong)] bg-[var(--ds-canvas)]',
      };
    case 'domain':
    case 'infrastructure':
      return {
        dot: 'bg-[var(--ds-warn)]',
        border: 'border-[var(--ds-hairline-strong)] bg-[var(--ds-canvas)]',
      };
    default:
      return {
        dot: 'bg-[var(--ds-fg-3)]',
        border: 'border-[var(--ds-hairline-strong)] bg-[var(--ds-canvas)]',
      };
  }
}

function ExternalIcon({ kind }: { kind: string }) {
  const cls = 'h-3.5 w-3.5 shrink-0';
  switch (kind) {
    case 'database':
      return <Database className={`${cls} text-[var(--ds-accent-text)]`} />;
    case 'cache':
      return <Zap className={`${cls} text-[var(--ds-warn-text)]`} />;
    case 'registry':
      return <Radio className={`${cls} text-[var(--ds-ok-text)]`} />;
    case 'mq':
      return <MessageSquare className={`${cls} text-[var(--ds-accent-text)]`} />;
    case 'search':
      return <Search className={`${cls} text-[var(--ds-warn-text)]`} />;
    case 'storage':
      return <HardDrive className={`${cls} text-[var(--ds-fg-2)]`} />;
    case 'proxy':
      return <Globe className={`${cls} text-[var(--ds-ok-text)]`} />;
    case 'auth':
      return <Shield className={`${cls} text-[var(--ds-danger-text)]`} />;
    default:
      return <Box className={`${cls} text-[var(--ds-fg-2)]`} />;
  }
}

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

function ComponentTopologyGraph({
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

function DirectoryTreeItem({
  node,
  depth,
  onOpenDir,
}: {
  node: DirectoryNode;
  depth: number;
  onOpenDir: (path: string) => void;
}) {
  const defaultOpen =
    node.highlight || (depth === 0 && (Boolean(node.badge) || node.name.toLowerCase() === 'src'));
  const [open, setOpen] = React.useState(defaultOpen);
  const hasChildren = node.is_dir && node.children.length > 0;

  return (
    <div>
      <div
        style={{ paddingLeft: `${depth * 14 + 8}px` }}
        className={`group flex h-[27px] items-center justify-between gap-2 rounded-sm pr-2 text-xs transition-colors ${
          node.highlight
            ? 'bg-[var(--ds-accent-soft)]/70 font-medium text-[var(--ds-fg)]'
            : 'text-[var(--ds-fg-2)] [@media(hover:hover)]:hover:bg-[var(--ds-hover)]'
        }`}
      >
        <button
          type="button"
          onClick={() => {
            if (hasChildren) setOpen((v) => !v);
            else if (node.is_dir) onOpenDir(node.abs_path);
          }}
          className="flex min-w-0 flex-1 items-center gap-1.5 text-left cursor-pointer"
        >
          {hasChildren ? (
            open ? (
              <ChevronDown className="h-3 w-3 shrink-0 text-[var(--ds-fg-3)]" />
            ) : (
              <ChevronRight className="h-3 w-3 shrink-0 text-[var(--ds-fg-3)]" />
            )
          ) : (
            <span className="w-3 shrink-0" />
          )}
          {node.is_dir ? (
            open ? (
              <FolderOpen className="h-3.5 w-3.5 shrink-0 text-[var(--ds-accent-text)]" />
            ) : (
              <Folder className="h-3.5 w-3.5 shrink-0 text-[var(--ds-fg-3)]" />
            )
          ) : (
            <FileCode2 className="h-3.5 w-3.5 shrink-0 text-[var(--ds-fg-3)]" />
          )}
          <span className="truncate font-mono-code text-xs">{node.name}</span>
          {node.badge && (
            <span
              className={`shrink-0 rounded-sm px-1.5 py-[1px] text-2xs font-medium ${
                node.highlight
                  ? 'bg-[var(--ds-accent)]/20 text-[var(--ds-accent-text)]'
                  : 'bg-[var(--ds-surface)] text-[var(--ds-fg-3)]'
              }`}
            >
              {node.badge}
            </span>
          )}
        </button>

        {node.is_dir && (
          <button
            type="button"
            onClick={() => onOpenDir(node.abs_path)}
            title={t('common.openDir')}
            className="hidden h-5 w-5 shrink-0 items-center justify-center rounded-sm text-[var(--ds-fg-3)] [@media(hover:hover)]:group-hover:inline-flex [@media(hover:hover)]:hover:bg-[var(--ds-active)] [@media(hover:hover)]:hover:text-[var(--ds-fg)] cursor-pointer"
          >
            <ExternalLink className="h-3 w-3" />
          </button>
        )}
      </div>

      {hasChildren && open && (
        <div>
          {node.children.map((child) => (
            <DirectoryTreeItem
              key={child.rel_path}
              node={child}
              depth={depth + 1}
              onOpenDir={onOpenDir}
            />
          ))}
        </div>
      )}
    </div>
  );
}

export function ServiceOverviewTab({
  service,
  snapshot,
  logs,
  onStart,
  onBuildAction,
  onJumpToLogs,
  onJumpToMonitor,
  onToast,
}: {
  service: Service;
  snapshot: ServiceRuntimeSnapshot | undefined;
  logs: LogEntry[];
  onStart: () => void;
  onBuildAction: (action: BuildAction) => void;
  onJumpToLogs: (filter?: 'all' | 'error' | 'warn') => void;
  onJumpToMonitor: () => void;
  onToast: (msg: string, tone?: 'ok' | 'error') => void;
}) {
  const { locale, t: tr } = useI18n();
  const [arch, setArch] = React.useState<ServiceArchitecture | null>(null);
  const [loading, setLoading] = React.useState(false);
  const [applyingName, setApplyingName] = React.useState(false);
  const reqSeqRef = React.useRef(0);
  const mountedRef = React.useRef(true);

  React.useEffect(() => {
    mountedRef.current = true;
    return () => {
      mountedRef.current = false;
    };
  }, []);

  const loadArch = React.useCallback(async () => {
    const seq = ++reqSeqRef.current;
    setLoading(true);
    try {
      const data = await api.inspectServiceArchitecture(service.id);
      if (!mountedRef.current || seq !== reqSeqRef.current) return;
      setArch(data);
    } catch (err) {
      if (!mountedRef.current || seq !== reqSeqRef.current) return;
      onToast(err instanceof Error ? err.message : tr('svcOverview.inspectFailed'), 'error');
    } finally {
      if (mountedRef.current && seq === reqSeqRef.current) {
        setLoading(false);
      }
    }
  }, [service.id, onToast, tr]);

  React.useEffect(() => {
    loadArch();
  }, [loadArch, service.name, service.root_dir, service.module_name, snapshot?.status, locale]);

  const handleOpenDir = async (path: string) => {
    try {
      await api.openPathInExplorer(path);
    } catch (err) {
      if (mountedRef.current) {
        onToast(err instanceof Error ? err.message : tr('common.openDirFailed'), 'error');
      }
    }
  };

  const handleApplyDetectedName = async () => {
    if (!arch?.detected_app_name) return;
    const detectedName = arch.detected_app_name;
    setApplyingName(true);
    try {
      await api.updateService(service.id, { name: detectedName });
      if (mountedRef.current) {
        onToast(tr('svcOverview.nameApplied', { name: detectedName }));
      }
    } catch (err) {
      if (mountedRef.current) {
        onToast(err instanceof Error ? err.message : tr('svcOverview.nameApplyFailed'), 'error');
      }
    } finally {
      if (mountedRef.current) {
        setApplyingName(false);
      }
    }
  };

  const isRunning = snapshot?.status === 'running' || snapshot?.status === 'starting';
  const showNameSuggestion =
    Boolean(arch?.detected_app_name) &&
    arch!.detected_app_name!.trim().toLowerCase() !== service.name.trim().toLowerCase();

  const liveBaseUrl = React.useMemo(() => {
    if (snapshot?.detected_urls && snapshot.detected_urls.length > 0) {
      return snapshot.detected_urls[0];
    }
    if (service.expected_port) {
      const ctx = arch?.context_path ?? '';
      return `http://localhost:${service.expected_port}${ctx}`;
    }
    return null;
  }, [snapshot?.detected_urls, service.expected_port, arch?.context_path]);

  const entryDisplay = React.useMemo(() => {
    if (arch?.main_class && arch.main_class !== service.command) {
      const parts = arch.main_class.split('.');
      const shortClass = parts[parts.length - 1];
      const pkg =
        parts.length > 1 ? parts.slice(0, -1).join('.') : service.module_name || tr('svcOverview.mainClass');
      return { primary: shortClass, secondary: pkg, copy: arch.main_class };
    }
    const dirLeaf = service.working_dir.split(/[\\/]/).filter(Boolean).pop() ?? service.working_dir;
    return {
      primary: service.command,
      secondary: tr('svcOverview.dirPrefix', {
        dir: service.module_name ? `./${service.module_name}` : dirLeaf,
      }),
      copy: service.command,
    };
  }, [arch?.main_class, service.command, service.module_name, service.working_dir, tr]);

  const tailLogs = React.useMemo(() => logs.slice(-8), [logs]);

  return (
    <div className="@container detail-scroll min-h-0 flex-1 overflow-y-auto pb-6 pt-1">
      <div className="space-y-5">
        {/* Real Service Name Banner */}
        {showNameSuggestion && arch?.detected_app_name && (
          <div className="flex items-center gap-2 text-xs text-[var(--ds-fg-2)]">
            <Sparkles className="size-3.5 shrink-0 text-[var(--ds-accent-text)]" />
            <span className="shrink-0">{tr('svcOverview.detected')}</span>
            <span className="truncate font-mono-code text-[var(--ds-fg)]"
              title={[arch.detected_app_name, arch.name_source].filter(Boolean).join(' · ')}>
              {arch.detected_app_name}
            </span>
            <Button
              className="ml-auto shrink-0 text-[var(--ds-accent-text)]"
              size="xs"
              variant="ghost"
              disabled={applyingName}
              onClick={handleApplyDetectedName}
            >
              {applyingName ? tr('svcOverview.applying') : tr('svcOverview.applyAsName')}
            </Button>
          </div>
        )}

        {/* Unified Flush 4-Column Spec Strip */}
        <div className="grid grid-cols-2 stat-grid overflow-hidden rounded-lg border border-[var(--ds-hairline)] bg-[var(--ds-surface-raised)] shadow-[var(--ds-card-shadow)] lg:grid-cols-4">
          <div className="min-w-0 px-3.5 py-2.5">
            <div className="flex h-4 items-center gap-1.5 text-2xs text-[var(--ds-fg-3)]">
              <Layers className="h-3 w-3 shrink-0" />
              <span>{tr('svcOverview.specArch')}</span>
            </div>
            <div
              title={arch?.architecture_pattern}
              className="mt-1 truncate text-sm leading-5 font-semibold text-[var(--ds-fg)]"
            >
              {arch ? shortenArchitectureLabel(arch.architecture_pattern) : loading ? tr('svcOverview.analyzing') : '—'}
            </div>
            <div
              title={arch?.build_tool_label}
              className="mt-0.5 truncate text-2xs text-[var(--ds-fg-2)]"
            >
              {arch ? shortenBuildToolLabel(arch.build_tool_label, locale) : service.kind}
            </div>
          </div>

          <div className="min-w-0 px-3.5 py-2.5">
            <div className="flex h-4 items-center justify-between gap-1 text-2xs text-[var(--ds-fg-3)]">
              <span className="flex items-center gap-1.5">
                <Server className="h-3 w-3 shrink-0" />
                <span>{tr('svcOverview.specEntry')}</span>
              </span>
              <CopyButton text={entryDisplay.copy} compact />
            </div>
            <div
              title={entryDisplay.copy}
              className="mt-1 truncate font-mono-code text-xs leading-5 font-semibold text-[var(--ds-fg)]"
            >
              {entryDisplay.primary}
            </div>
            <div
              title={entryDisplay.secondary}
              className="mt-0.5 truncate font-mono-code text-2xs text-[var(--ds-fg-3)]"
            >
              {entryDisplay.secondary}
            </div>
          </div>

          <div className="min-w-0 px-3.5 py-2.5">
            <div className="flex h-4 items-center gap-1.5 text-2xs text-[var(--ds-fg-3)]">
              <Globe className="h-3 w-3 shrink-0" />
              <span>{tr('svcOverview.specEndpoint')}</span>
            </div>
            <div className="mt-1 flex h-5 items-center gap-1">
              {liveBaseUrl ? (
                <button
                  type="button"
                  onClick={() => openExternalUrl(liveBaseUrl)}
                  className="inline-flex min-w-0 items-center gap-1 truncate font-mono-code text-xs leading-5 font-semibold text-[var(--ds-accent-text)] hover:underline cursor-pointer"
                >
                  <span className="truncate">{liveBaseUrl.replace(/^https?:\/\//, '')}</span>
                  <ExternalLink className="h-3 w-3 shrink-0" />
                </button>
              ) : (
                <span className="text-sm font-medium text-[var(--ds-fg-3)]">
                  {tr('svcOverview.portNotSet')}
                </span>
              )}
            </div>
            <div className="mt-0.5 truncate font-mono-code text-2xs text-[var(--ds-fg-3)]">
              {(service.spring_profile
                ? `profile: ${service.spring_profile}`
                : arch?.active_profiles?.length
                  ? `profile: ${arch.active_profiles.join(', ')}`
                  : arch?.config_files?.[0] ?? tr('svcOverview.defaultEnv'))}
            </div>
          </div>

          <div className="min-w-0 px-3.5 py-2.5">
            <div className="flex h-4 items-center justify-between gap-1 text-2xs text-[var(--ds-fg-3)]">
              <span className="flex items-center gap-1.5">
                <Package className="h-3 w-3 shrink-0" />
                <span>{tr('svcOverview.specArtifact')}</span>
              </span>
              {arch?.latest_artifact?.is_newer_than_start && (
                <span className="rounded-sm bg-[var(--ds-warn-soft)] px-1 py-[1px] text-2xs font-medium text-[var(--ds-warn-text)]">
                  {tr('svcOverview.newArtifact')}
                </span>
              )}
            </div>
            {arch?.latest_artifact ? (
              <>
                <div
                  title={arch.latest_artifact.path}
                  className="mt-1 truncate font-mono-code text-xs leading-5 font-semibold text-[var(--ds-fg)]"
                >
                  {arch.latest_artifact.name}
                </div>
                <div className="mt-0.5 flex items-center gap-1.5 text-2xs text-[var(--ds-fg-2)] tabular-nums">
                  <span>{arch.latest_artifact.size_mb.toFixed(1)} MB</span>
                  <span className="text-[var(--ds-fg-3)]">·</span>
                  <span className="text-[var(--ds-fg-3)]">
                    {formatRelativeTime(arch.latest_artifact.updated_at)}
                  </span>
                </div>
              </>
            ) : (
              <>
                <div className="mt-1 text-sm leading-5 font-semibold text-[var(--ds-fg)]">
                  {service.kind.startsWith('java_')
                    ? tr('svcOverview.noJarYet')
                    : service.kind === 'python'
                      ? tr('svcOverview.venvDirect')
                      : tr('svcOverview.sourceDirect')}
                </div>
                <div className="mt-0.5 flex items-center justify-between text-2xs text-[var(--ds-fg-3)]">
                  <span>
                    {service.kind.startsWith('java_')
                      ? tr('svcOverview.buildOnDemand')
                      : service.kind === 'python'
                        ? tr('svcOverview.venvHint')
                        : tr('svcOverview.hmrSupported')}
                  </span>
                  {service.kind.startsWith('java_') && !isRunning && (
                    <button
                      type="button"
                      onClick={() => onBuildAction('package')}
                      className="font-medium text-[var(--ds-accent-text)] hover:underline cursor-pointer"
                    >
                      {tr('svcOverview.packageNow')}
                    </button>
                  )}
                </div>
              </>
            )}
          </div>
        </div>

        {/*
          Pane-width driven layout:
          narrow   topology / tree / details stacked
          medium   topology on top, tree beside details
          wide     topology over details, tree as a full-height side column
        */}
        <div className="grid grid-cols-1 items-start gap-x-4 gap-y-5 @2xl:grid-cols-12 @min-[74rem]:grid-cols-[minmax(0,1fr)_minmax(320px,400px)] @min-[74rem]:grid-rows-[auto_1fr]">
          {/* Multi-module Horizontal Component Topology */}
          <section className="min-w-0 space-y-2 @2xl:col-span-12 @min-[74rem]:col-span-1">
            <div className="flex flex-wrap items-center justify-between gap-2">
              <div className="flex items-center gap-2">
                <GitBranch className="h-3.5 w-3.5 text-[var(--ds-accent-text)]" />
                <h3 className="text-sm font-semibold text-[var(--ds-fg)]">
                  {tr('svcOverview.topologyTitle')}
                </h3>
                {arch && arch.modules.length > 0 && (
                  <span className="text-2xs text-[var(--ds-fg-3)] tabular-nums">
                    {tr('svcOverview.topologyCount', {
                      modules: arch.modules.length,
                      edges: arch.edges.length,
                    })}
                  </span>
                )}
              </div>
              <div className="flex items-center gap-3 text-2xs text-[var(--ds-fg-3)]">
                <span className="hidden items-center gap-3 sm:inline-flex">
                  <span className="inline-flex items-center gap-1">
                    <span className="h-1.5 w-2.5 rounded-full bg-[var(--ds-accent)]" />
                    {tr('svcOverview.legendDeps')}
                  </span>
                  <span className="inline-flex items-center gap-1">
                    <span className="h-1.5 w-2.5 rounded-full bg-[var(--ds-ok)]" />
                    {tr('svcOverview.legendReferenced')}
                  </span>
                </span>
                <Button size="xs" variant="ghost" disabled={loading} onClick={loadArch}>
                  <RefreshCw className={`h-3 w-3 ${loading ? 'animate-spin' : ''}`} />
                  {tr('common.refresh')}
                </Button>
              </div>
            </div>

            <ComponentTopologyGraph
              modules={arch?.modules ?? []}
              edges={arch?.edges ?? []}
              onOpenDir={handleOpenDir}
            />
          </section>

            {/* Left: Reference Directory Structure Tree */}
            <section className="overflow-hidden rounded-lg border border-[var(--ds-hairline)] bg-[var(--ds-surface-raised)] shadow-[var(--ds-card-shadow)] @2xl:col-span-5 @min-[74rem]:col-span-1 @min-[74rem]:col-start-2 @min-[74rem]:row-span-2 @min-[74rem]:row-start-1">
              <div className="flex items-center justify-between gap-2 border-b border-[var(--ds-hairline)] px-3.5 py-2.5">
                <div className="flex min-w-0 items-center gap-1.5">
                  <FolderOpen className="h-3.5 w-3.5 shrink-0 text-[var(--ds-fg-2)]" />
                  <span className="text-xs font-semibold text-[var(--ds-fg)]">
                    {tr('svcOverview.dirTreeTitle')}
                  </span>
                </div>
                {arch?.root_dir && (
                  <button
                    type="button"
                    onClick={() => handleOpenDir(arch.root_dir)}
                    title={arch.root_dir}
                    className="inline-flex max-w-[180px] items-center gap-1 truncate font-mono-code text-2xs text-[var(--ds-fg-3)] hover:text-[var(--ds-fg)] cursor-pointer"
                  >
                    <span className="truncate">{arch.root_dir.split(/[\\/]/).pop()}</span>
                    <ExternalLink className="h-2.5 w-2.5 shrink-0" />
                  </button>
                )}
              </div>
              <div className="max-h-[300px] overflow-y-auto p-2 @min-[74rem]:max-h-[640px]">
                {arch && arch.directory_tree.length > 0 ? (
                  arch.directory_tree.map((node) => (
                    <DirectoryTreeItem
                      key={node.rel_path}
                      node={node}
                      depth={0}
                      onOpenDir={handleOpenDir}
                    />
                  ))
                ) : (
                  <div className="px-3 py-5 text-center text-xs text-[var(--ds-fg-3)]">
                    {loading ? tr('svcOverview.scanningDir') : tr('svcOverview.noDirTree')}
                  </div>
                )}
              </div>
            </section>

            {/* Right: Flush Middleware List + Quick Runtime Peek */}
            <div className="grid min-w-0 grid-cols-1 items-start gap-4 @2xl:col-span-7 @min-[74rem]:col-span-1 @min-[74rem]:col-start-1 @min-[74rem]:row-start-2 @min-[74rem]:grid-cols-2">
              {/* External Components (flush single-column rows -> zero truncation, zero orphan cell) */}
              <section className="overflow-hidden rounded-lg border border-[var(--ds-hairline)] bg-[var(--ds-surface-raised)] shadow-[var(--ds-card-shadow)]">
                <div className="flex items-center justify-between border-b border-[var(--ds-hairline)] px-3.5 py-2.5">
                  <div className="flex items-center gap-1.5">
                    <Database className="h-3.5 w-3.5 text-[var(--ds-fg-2)]" />
                    <span className="text-xs font-semibold text-[var(--ds-fg)]">
                      {tr('svcOverview.extTitle')}
                    </span>
                  </div>
                  <span className="text-2xs text-[var(--ds-fg-3)] tabular-nums">
                    {tr('svcOverview.extCount', { count: arch?.external_components.length ?? 0 })}
                  </span>
                </div>

                {arch && arch.external_components.length > 0 ? (
                  <div className="divide-y divide-[var(--ds-hairline)]">
                    {arch.external_components.map((comp: ExternalComponent, idx: number) => (
                      <div
                        key={`${comp.kind}-${comp.name}-${idx}`}
                        className="flex items-center justify-between gap-3 px-3.5 py-2 text-xs"
                      >
                        <div className="flex min-w-0 items-center gap-2.5">
                          <ExternalIcon kind={comp.kind} />
                          <span className="shrink-0 font-medium text-[var(--ds-fg)]">
                            {comp.name}
                          </span>
                          {comp.target && (
                            <span
                              title={comp.target}
                              className="truncate font-mono-code text-xs text-[var(--ds-fg-2)]"
                            >
                              {comp.target}
                            </span>
                          )}
                        </div>
                        <span className="shrink-0 rounded-sm bg-[var(--ds-surface)] px-1.5 py-[1px] font-mono-code text-2xs text-[var(--ds-fg-3)]">
                          {comp.source.split('/').pop()}
                        </span>
                      </div>
                    ))}
                  </div>
                ) : (
                  <div className="px-3.5 py-4 text-xs text-[var(--ds-fg-3)]">
                    {tr('svcOverview.extEmpty')}
                  </div>
                )}

                {arch && arch.sibling_service_links.length > 0 && (
                  <div className="space-y-1 border-t border-[var(--ds-hairline)] bg-[var(--ds-ok-soft)]/35 px-3.5 py-2">
                    {arch.sibling_service_links.map((link, i) => (
                      <div
                        key={i}
                        className="flex items-center gap-1.5 text-2xs text-[var(--ds-ok-text)]"
                      >
                        <Globe className="h-3 w-3 shrink-0" />
                        <span className="truncate">{link}</span>
                      </div>
                    ))}
                  </div>
                )}
              </section>

              {/* Runtime Quick Peek */}
              <section className="overflow-hidden rounded-lg border border-[var(--ds-hairline)] bg-[var(--ds-surface-raised)] shadow-[var(--ds-card-shadow)]">
                <div className="flex items-center justify-between border-b border-[var(--ds-hairline)] px-3.5 py-2.5">
                  <div className="flex items-center gap-1.5">
                    <Terminal className="h-3.5 w-3.5 text-[var(--ds-fg-2)]" />
                    <span className="text-xs font-semibold text-[var(--ds-fg)]">
                      {tr('svcOverview.runtimePeekTitle')}
                    </span>
                    {snapshot?.stale_reason && (
                      <Tag tone="warn">
                        <AlertTriangle className="h-2.5 w-2.5" />
                        {tr('svcOverview.staleBadge')}
                      </Tag>
                    )}
                  </div>
                  <div className="flex items-center gap-3">
                    <button
                      type="button"
                      onClick={onJumpToMonitor}
                      className="inline-flex items-center gap-1 text-2xs font-medium text-[var(--ds-fg-2)] hover:text-[var(--ds-fg)] cursor-pointer"
                    >
                      <Cpu className="h-3 w-3" />
                      {tr('detail.tabMonitor')}
                    </button>
                    <button
                      type="button"
                      onClick={() => onJumpToLogs('all')}
                      className="inline-flex items-center gap-1 text-2xs font-medium text-[var(--ds-accent-text)] hover:underline cursor-pointer"
                    >
                      {tr('svcOverview.fullLogs')}
                      <ArrowRight className="h-3 w-3" />
                    </button>
                  </div>
                </div>

                {tailLogs.length > 0 ? (
                  <div className="bg-[var(--ds-term-bg)] px-3.5 py-2.5 font-mono-code text-2xs leading-[1.6] text-[var(--ds-term-fg)]">
                    {tailLogs.map((entry) => (
                      <div key={entry.seq} className="truncate">
                        <AnsiLine text={entry.text} searchQuery="" onOpenUrl={openExternalUrl} />
                      </div>
                    ))}
                  </div>
                ) : (
                  <div className="flex flex-wrap items-center justify-between gap-3 px-4 py-3.5">
                    <div className="text-xs text-[var(--ds-fg-2)]">
                      {isRunning
                        ? tr('svcOverview.waitingFirstLog')
                        : tr('svcOverview.notStartedHint')}
                    </div>
                    {!isRunning && (
                      <div className="flex items-center gap-2">
                        <Button size="xs" variant="success" onClick={onStart}>
                          <Play className="h-3 w-3 fill-current" />
                          {tr('svcOverview.startNow')}
                        </Button>
                        {service.kind.startsWith('java_') && (
                          <Button
                            size="xs"
                            variant="secondary"
                            onClick={() => onBuildAction('build_and_start')}
                          >
                            <Hammer className="h-3 w-3" />
                            {tr('row.buildAndStart')}
                          </Button>
                        )}
                      </div>
                    )}
                  </div>
                )}
              </section>
            </div>
        </div>
      </div>
    </div>
  );
}

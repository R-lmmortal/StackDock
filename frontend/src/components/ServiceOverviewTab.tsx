import React from 'react';
import {
  AlertTriangle,
  ArrowRight,
  Cpu,
  Database,
  ExternalLink,
  FolderOpen,
  GitBranch,
  Globe,
  Hammer,
  Layers,
  Package,
  Play,
  RefreshCw,
  Server,
  Sparkles,
  Terminal,
} from 'lucide-react';
import {
  api,
  openExternalUrl,
  type BuildAction,
  type ExternalComponent,
  type LogEntry,
  type Service,
  type ServiceArchitecture,
  type ServiceRuntimeSnapshot,
} from '../api';
import { Button, CopyButton, Tag } from './UiPrimitives';
import { AnsiLine } from '../utils/ansi';
import { useI18n } from '../i18n';
import { DirectoryTreeItem } from './serviceOverview/DirectoryTree';
import { ExternalIcon } from './serviceOverview/ExternalIcon';
import { ComponentTopologyGraph } from './serviceOverview/TopologyGraph';
import {
  formatRelativeTime,
  shortenArchitectureLabel,
  shortenBuildToolLabel,
} from './serviceOverview/format';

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
                        : service.kind === 'go'
                          ? tr('svcOverview.goHint')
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
                        <AnsiLine
                          text={entry.text}
                          level={entry.level}
                          searchQuery=""
                          onOpenUrl={openExternalUrl}
                        />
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

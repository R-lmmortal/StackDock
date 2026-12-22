import { version as appVersion } from '../package.json';
import { mergeRefreshedSnapshots, type RefreshScheduler } from './utils/refreshSync';
import { useServiceLogs } from './hooks/useServiceLogs';
import { useRailCompact } from './components/NavigationRail';
import { leaveConfig } from './pages/dock/ConfigGuard';
import React from 'react';
import { Search, Layers, FolderPlus } from 'lucide-react';
import {
  api,
  isTauriRuntime,
  subscribeProjectStartFailed,
  type Overview,
  type Project,
  type SecretEntryMeta,
  type Service,
  type ServiceRuntimeSnapshot,
  type ServiceTelemetryPoint,
  type Settings,
  type SettingsUpdateIn,
  type Toolchain,
} from './api';
import { TopBar } from './components/TitleBar';
import { Button, Kbd, PanelErrorBoundary } from './components/UiPrimitives';
import { LaunchStatus } from './components/LaunchStatus';
import { DockPage } from './pages/DockPage';
import { applyAppearance } from './utils/appearance';
import { isAbnormal } from './utils/health';
import { writeStored } from './utils/storage';
import { formatShortcut, IS_MAC } from './utils/platform';
import { normalizeLocaleSetting, useI18n } from './i18n';
import { AppSidebar, MobileNav } from './app/AppNavigation';
import { NAV_ITEMS, readCachedSelectedService, readCachedTab, type TabKey } from './app/navigation';
import { SecretDrawer } from './app/SecretDrawer';
import { Toasts } from './app/Toast';
import { useToasts } from './app/useToasts';
import { normalizeThemeSetting, useConsoleTheme, useTheme } from './app/useTheme';
import { useGlobalShortcuts } from './app/useGlobalShortcuts';
import { useFailureToasts } from './app/useFailureToasts';
import { useLaunchProgress } from './app/useLaunchProgress';
import { useRuntimeEvents } from './app/useRuntimeEvents';

const ImportDirectoryDrawer = React.lazy(() =>
  import('./components/ImportDirectoryDrawer').then((m) => ({ default: m.ImportDirectoryDrawer })),
);
const BundleImportDrawer = React.lazy(() =>
  import('./components/BundleImportDrawer').then((m) => ({ default: m.BundleImportDrawer })),
);
const ProjectDrawer = React.lazy(() =>
  import('./components/ProjectServiceDrawers').then((m) => ({ default: m.ProjectDrawer })),
);
const NewServiceDrawer = React.lazy(() =>
  import('./components/ProjectServiceDrawers').then((m) => ({ default: m.NewServiceDrawer })),
);

const OverviewPage = React.lazy(() =>
  import('./pages/OverviewPage').then((m) => ({ default: m.OverviewPage })),
);
const PortsPage = React.lazy(() =>
  import('./pages/PortsPage').then((m) => ({ default: m.PortsPage })),
);
const SettingsPage = React.lazy(() =>
  import('./pages/SettingsPage').then((m) => ({ default: m.SettingsPage })),
);
const ToolchainsPage = React.lazy(() =>
  import('./pages/ToolchainsPage').then((m) => ({ default: m.ToolchainsPage })),
);

const WorkflowDrawer = React.lazy(() =>
  import('./components/Workflows').then((m) => ({ default: m.WorkflowDrawer })),
);
const ServiceSearch = React.lazy(() =>
  import('./components/ServiceSearch').then((m) => ({ default: m.ServiceSearch })),
);
const Aggregate = React.lazy(() =>
  import('./components/Aggregate').then((m) => ({ default: m.Aggregate })),
);

export function App() {
  const { localeSetting, setLocaleSetting, t } = useI18n();
  const macDesktop = IS_MAC && isTauriRuntime();
  const { compact: railCompact, toggleCompact: toggleRailCompact } = useRailCompact();
  const [tab, changeTab] = React.useState<TabKey>(readCachedTab);
  const setTab = React.useCallback((next: TabKey) => {
    if (next === 'dock') changeTab(next);
    else leaveConfig(() => changeTab(next));
  }, []);
  const { themeSetting, setThemeSetting } = useTheme();

  const [overview, setOverview] = React.useState<Overview | null>(null);
  const [projects, setProjects] = React.useState<Project[]>([]);
  const [services, setServices] = React.useState<Service[]>([]);
  const [toolchains, setToolchains] = React.useState<Toolchain[]>([]);
  const [secrets, setSecrets] = React.useState<SecretEntryMeta[]>([]);
  const [settings, setSettings] = React.useState<Settings | null>(null);
  useConsoleTheme(settings);
  const [snapshots, setSnapshots] = React.useState<Record<string, ServiceRuntimeSnapshot>>({});
  const [panel, setPanel] = React.useState<'workflow' | 'search' | null>(null);
  const [workflowProject, setWorkflowProject] = React.useState<string | null>(null);
  const [aggregateIds, setAggregateIds] = React.useState<string[]>([]);
  const [telemetryByService, setTelemetryByService] = React.useState<
    Record<string, ServiceTelemetryPoint[]>
  >({});
  const [selectedServiceId, setSelectedServiceId] = React.useState<string | null>(
    readCachedSelectedService,
  );

  const settingsQueue = React.useRef(Promise.resolve());
  const validIds = React.useRef<Set<string> | null>(null);
  const mountedRef = React.useRef(true);
  const latestStatus = React.useRef(new Map<string, ServiceRuntimeSnapshot>());
  const schedulerRef = React.useRef<RefreshScheduler | null>(null);

  // Drawers
  const [importDrawerOpen, setImportDrawerOpen] = React.useState(false);
  const [importTargetProjectId, setImportTargetProjectId] = React.useState<string | null>(null);
  const [bundleDrawerOpen, setBundleDrawerOpen] = React.useState(false);

  const [projectDrawerOpen, setProjectDrawerOpen] = React.useState(false);
  const [editingProject, setEditingProject] = React.useState<Project | null>(null);

  const [newServiceDrawerOpen, setNewServiceDrawerOpen] = React.useState(false);
  const [newServiceProjectId, setNewServiceProjectId] = React.useState<string | null>(null);

  // Secret drawer
  const [newSecretOpen, setNewSecretOpen] = React.useState(false);

  const { toasts, showToast, closeToast, closeTopic } = useToasts();
  const launches = useLaunchProgress();
  /** The service whose failure should be shown in the log once its lines are loaded. */
  const [failureTarget, setFailureTarget] = React.useState<string | null>(null);

  React.useEffect(() => writeStored('ds-active-tab', tab), [tab]);
  React.useEffect(() => writeStored('ds-selected-service', selectedServiceId), [selectedServiceId]);

  React.useLayoutEffect(() => {
    if (!settings) return;
    applyAppearance({
      ui_font: settings.ui_font,
      code_font: settings.code_font,
      ui_font_size: settings.ui_font_size,
      log_font_size: settings.log_font_size,
    });
  }, [settings]);

  const watchIds = aggregateIds.length
    ? aggregateIds
    : selectedServiceId
      ? [selectedServiceId]
      : [];
  const { logsByService, evictedLogs, handleClearServiceLogs } = useServiceLogs(
    tab === 'dock' ? watchIds.filter((id) => services.some((s) => s.id === id)) : [],
    settings?.log_buffer_lines ?? 3000,
    showToast,
  );

  const refresh = React.useCallback(
    async (kinds: Set<string>) => {
      const full = kinds.has('all') || kinds.has('tray_refresh') || !validIds.current;
      const need = (...keys: string[]) => full || keys.some((key) => kinds.has(key));
      const statusUpdates = new Map<string, ServiceRuntimeSnapshot>();
      latestStatus.current = statusUpdates;
      try {
        const [ov, projs, svcs, tcs, secs, cfg, snaps] = await Promise.all([
          api.getOverview(),
          need('projects', 'toolchains') ? api.listProjects() : null,
          need('projects', 'toolchains', 'services') ? api.listServices() : null,
          need('toolchains') ? api.listToolchains() : null,
          need('secrets') ? api.listSecrets() : null,
          need('settings') ? api.getSettings() : null,
          full ? api.getRuntimeSnapshots() : null,
        ]);
        if (!mountedRef.current) return;
        setOverview(ov);
        if (projs) setProjects(projs);
        if (svcs) {
          const ids = new Set(svcs.map((s) => s.id));
          validIds.current = ids;
          setServices(svcs);
          setSelectedServiceId((prev) => (prev && ids.has(prev) ? prev : (svcs[0]?.id ?? null)));
          setTelemetryByService((prev) =>
            Object.fromEntries(Object.entries(prev).filter(([id]) => ids.has(id))),
          );
          setAggregateIds((prev) => prev.filter((id) => ids.has(id)));
          setSnapshots((prev) => mergeRefreshedSnapshots(prev, snaps, statusUpdates, ids));
        }
        if (tcs) setToolchains(tcs);
        if (secs) setSecrets(secs);
        if (cfg) {
          setSettings(cfg);
          setThemeSetting(normalizeThemeSetting(cfg.theme));
          if (cfg.locale) {
            setLocaleSetting(normalizeLocaleSetting(cfg.locale));
          }
        }
      } catch (err) {
        if (mountedRef.current) {
          showToast(err instanceof Error ? err.message : t('app.loadFailed'), 'error');
        }
      }
    },
    [showToast, setLocaleSetting, setThemeSetting, t],
  );
  const refreshRef = React.useRef(refresh);
  refreshRef.current = refresh;
  const fetchAll = React.useCallback(
    () => schedulerRef.current?.enqueue('all', true) ?? refreshRef.current(new Set(['all'])),
    [],
  );

  React.useEffect(() => {
    const unlisten = subscribeProjectStartFailed((message) => showToast(message, 'error'));
    return () => {
      unlisten.then((fn) => fn());
    };
  }, [showToast]);

  useRuntimeEvents({
    refreshRef,
    schedulerRef,
    mountedRef,
    validIds,
    latestStatus,
    setSnapshots,
    setTelemetryByService,
  });

  const openImportDrawer = React.useCallback((projectId?: string | null) => {
    setImportTargetProjectId(projectId ?? null);
    setImportDrawerOpen(true);
  }, []);

  const openNewProject = React.useCallback(() => {
    setEditingProject(null);
    setProjectDrawerOpen(true);
  }, []);

  const openEditProject = React.useCallback((project: Project) => {
    setEditingProject(project);
    setProjectDrawerOpen(true);
  }, []);

  const openNewService = React.useCallback((projectId?: string | null) => {
    setNewServiceProjectId(projectId ?? null);
    setNewServiceDrawerOpen(true);
  }, []);

  const openCreateSecret = React.useCallback(() => setNewSecretOpen(true), []);

  useGlobalShortcuts({
    setTab,
    setPanel,
    fetchAll,
    openImportDrawer,
    toggleRail: toggleRailCompact,
  });

  /** Every setting applies at once. A failed save restores the stored values. */
  function handleChangeSettings(patch: SettingsUpdateIn) {
    setSettings((prev) => (prev ? { ...prev, ...patch } : prev));
    if (patch.theme) setThemeSetting(patch.theme);
    if (patch.locale) setLocaleSetting(patch.locale);
    // One at a time, so that quick changes are stored in the order they were made.
    settingsQueue.current = settingsQueue.current.then(async () => {
      try {
        await api.updateSettings(patch);
        if (patch.locale) fetchAll();
      } catch (err) {
        showToast(err instanceof Error ? err.message : t('common.saveFailed'), 'error', {
          topic: 'settings',
        });
        fetchAll();
      }
    });
  }

  async function handleStopAllServices() {
    try {
      await api.stopAllServices();
      showToast(t('app.stoppedAll'));
    } catch (err) {
      showToast(err instanceof Error ? err.message : t('common.stopFailed'), 'error');
    }
  }

  async function handleDetectToolchains() {
    try {
      const list = await api.detectToolchains();
      showToast(t('app.detectDone', { count: list.length }));
    } catch (err) {
      showToast(err instanceof Error ? err.message : t('app.detectFailed'), 'error');
    }
  }

  async function handleDeleteSecret(key: string) {
    try {
      await api.deleteSecret(key);
      showToast(t('app.secretDeleted'));
    } catch (err) {
      showToast(err instanceof Error ? err.message : t('common.deleteFailed'), 'error');
    }
  }

  async function handleClearActivity() {
    try {
      await api.clearActivityLogs();
      showToast(t('app.activityCleared'));
    } catch (err) {
      showToast(err instanceof Error ? err.message : t('app.activityClearFailed'), 'error');
    }
  }

  const jdks = React.useMemo(() => toolchains.filter((t) => t.kind === 'jdk'), [toolchains]);

  const { runningCount, abnormalCount, totalMemoryMb } = React.useMemo(() => {
    let n = 0;
    let abnormal = 0;
    let mem = 0;
    for (const s of Object.values(snapshots)) {
      if (isAbnormal(s)) abnormal += 1;
      if (s.status === 'running' || s.status === 'starting') {
        n += 1;
        if (s.memory_mb) mem += s.memory_mb;
      }
    }
    return {
      runningCount: n,
      abnormalCount: abnormal,
      totalMemoryMb: Math.round(mem * 10) / 10,
    };
  }, [snapshots]);

  const activeNav = NAV_ITEMS.find((n) => n.key === tab) ?? NAV_ITEMS[0];
  const showTopImport = (tab === 'dock' && projects.length > 0) || tab === 'overview';
  function selectService(id: string | null) {
    if (id !== selectedServiceId) leaveConfig(() => setSelectedServiceId(id));
  }
  function showFailure(id: string) {
    leaveConfig(() => {
      changeTab('dock');
      setAggregateIds([]);
      setSelectedServiceId(id);
      setFailureTarget(id);
    });
  }
  useFailureToasts({ services, snapshots, showToast, closeTopic, onShowLog: showFailure });
  function openService(id: string) {
    setTab('dock');
    setAggregateIds([]);
    selectService(id);
    setPanel(null);
  }
  function openWorkflow(projectId: string | null = null) {
    setWorkflowProject(projectId);
    setPanel('workflow');
  }
  function openLogs(ids: string[]) {
    setTab('dock');
    leaveConfig(() => setAggregateIds(ids));
    setPanel(null);
  }
  const topBarActions = (
    <>
      <button
        type="button"
        title={t('topbar.searchTitle', { shortcut: formatShortcut('K') })}
        aria-label={t('topbar.searchAria')}
        onClick={() => setPanel('search')}
        className="inline-flex h-7 items-center gap-1.5 rounded-md bg-[var(--ds-surface)]/75 px-2 text-xs text-[var(--ds-fg-2)] ring-1 ring-inset ring-[var(--ds-hairline)] [@media(hover:hover)]:hover:bg-[var(--ds-surface-raised)] [@media(hover:hover)]:hover:text-[var(--ds-fg)] active:scale-[0.97] transition-[transform,background-color,color] duration-150 cursor-pointer"
      >
        <Search className="h-3.5 w-3.5" />
        <Kbd className="hidden bg-transparent px-1 py-0 text-2xs ring-0 min-[920px]:inline-flex">
          {formatShortcut('K')}
        </Kbd>
      </button>
      {projects.length > 0 && tab === 'dock' && (!services.length || aggregateIds.length > 0) && (
        <Button size="xs" onClick={() => openWorkflow()}>
          <Layers className="h-3.5 w-3.5" />
          {t('topbar.workflow')}
        </Button>
      )}
      {showTopImport && (
        <Button size="xs" variant="secondary" onClick={() => openImportDrawer(null)}>
          <FolderPlus className="h-3.5 w-3.5" />
          {t('topbar.importProject')}
        </Button>
      )}
    </>
  );

  return (
    <div
      className={`app-shell relative flex h-screen w-screen flex-col overflow-hidden bg-[var(--ds-shell)] text-[var(--ds-fg)] md:flex-row ${
        macDesktop ? '' : 'ring-1 ring-inset ring-[var(--ds-hairline-strong)]'
      }`}
    >
      <a
        href="#main-content"
        className="sr-only focus:not-sr-only focus:fixed focus:top-2 focus:left-2 focus:z-[60] focus:rounded-md focus:bg-[var(--ds-accent)] focus:px-3 py-1.5 text-xs font-medium text-white"
      >
        {t('nav.skipToMain')}
      </a>

      {/* Left calm Apple-style matte sidebar */}
      <AppSidebar
        compact={railCompact}
        onToggleCompact={toggleRailCompact}
        tab={tab}
        onSelectTab={setTab}
        status={{
          runningCount,
          abnormalCount,
          totalMemoryMb,
          version: overview?.app_version ?? appVersion,
          onShowAbnormal: () => setTab('overview'),
          onStopAll: handleStopAllServices,
        }}
      />

      {/* Right main cabin */}
      <div className="flex min-h-0 min-w-0 flex-1 flex-col">
        <TopBar
          title={t(activeNav.labelKey)}
          subtitle={t(activeNav.subtitleKey)}
          actions={topBarActions}
          railCompact={railCompact}
          onToggleRail={toggleRailCompact}
        />

        <main
          id="main-content"
          tabIndex={-1}
          className="shadow-[var(--ds-workspace-shadow)] mx-2.5 mb-2.5 min-h-0 flex-1 overflow-hidden rounded-xl border border-[var(--ds-workspace-border)] bg-[var(--ds-canvas)] focus:outline-none md:ml-0"
        >
          <PanelErrorBoundary resetKey={tab}>
            <React.Suspense fallback={<div className="p-4 text-sm">{t('common.loading')}</div>}>
              <div key={tab} className="h-full animate-view-in">
                {tab === 'dock' && aggregateIds.length > 0 && (
                  <Aggregate
                    services={services.filter((s) => aggregateIds.includes(s.id))}
                    logs={logsByService}
                    close={() => setAggregateIds([])}
                    limit={settings?.log_buffer_lines ?? 3000}
                  />
                )}
                {tab === 'dock' && !aggregateIds.length && (
                  <DockPage
                    projects={projects}
                    services={services}
                    toolchains={toolchains}
                    secrets={secrets}
                    snapshots={snapshots}
                    launches={launches}
                    logsByService={logsByService}
                    evictedLogs={evictedLogs}
                    failureTarget={failureTarget}
                    onFailureShown={() => setFailureTarget(null)}
                    onShowFailure={showFailure}
                    telemetryByService={telemetryByService}
                    logBufferLimit={settings?.log_buffer_lines ?? 3000}
                    selectedServiceId={selectedServiceId}
                    onSelectService={selectService}
                    onOpenWorkflow={() => openWorkflow()}
                    onOpenImport={openImportDrawer}
                    onOpenBundleImport={() => setBundleDrawerOpen(true)}
                    onOpenNewProject={openNewProject}
                    onOpenEditProject={openEditProject}
                    onOpenNewService={openNewService}
                    onDetectToolchains={handleDetectToolchains}
                    onClearServiceLogs={handleClearServiceLogs}
                    onToast={showToast}
                  />
                )}
                {tab === 'overview' && (
                  <OverviewPage
                    overview={overview}
                    projects={projects}
                    services={services}
                    snapshots={snapshots}
                    onOpenImport={() => openImportDrawer(null)}
                    onDetectToolchains={handleDetectToolchains}
                    onClearActivity={handleClearActivity}
                    onOpenPorts={() => setTab('ports')}
                    onSelectService={openService}
                    onShowFailure={showFailure}
                  />
                )}
                {tab === 'ports' && (
                  <PortsPage onSelectServiceAndGoDock={openService} onToast={showToast} />
                )}
                {tab === 'toolchains' && (
                  <ToolchainsPage
                    toolchains={toolchains}
                    secrets={secrets}
                    onOpenAddSecret={openCreateSecret}
                    onDeleteSecret={handleDeleteSecret}
                    onToast={showToast}
                  />
                )}
                {tab === 'settings' && (
                  <SettingsPage
                    settings={settings}
                    themeSetting={themeSetting}
                    localeSetting={localeSetting}
                    onChange={handleChangeSettings}
                    onToast={showToast}
                  />
                )}
              </div>
            </React.Suspense>
          </PanelErrorBoundary>
        </main>
      </div>

      {/* Compact responsive bottom navigation rail (< 768px) */}
      <MobileNav tab={tab} onSelectTab={setTab} />

      <React.Suspense fallback={null}>
        {panel === 'workflow' && (
          <WorkflowDrawer
            projects={projects}
            services={services}
            snapshots={snapshots}
            selected={selectedServiceId}
            initialProject={workflowProject}
            openLogs={openLogs}
            jump={openService}
            toast={showToast}
            close={() => setPanel(null)}
          />
        )}
        {panel === 'search' && (
          <ServiceSearch
            projects={projects}
            services={services}
            snapshots={snapshots}
            jump={openService}
            openSet={openWorkflow}
            toast={showToast}
            close={() => setPanel(null)}
          />
        )}
        {importDrawerOpen && (
          <ImportDirectoryDrawer
            open={importDrawerOpen}
            projects={projects}
            jdks={jdks}
            initialProjectId={importTargetProjectId}
            onClose={() => setImportDrawerOpen(false)}
            onImported={(firstServiceId) => {
              if (firstServiceId) selectService(firstServiceId);
              setTab('dock');
            }}
            onToast={showToast}
          />
        )}
        {bundleDrawerOpen && (
          <BundleImportDrawer
            open={bundleDrawerOpen}
            onClose={() => setBundleDrawerOpen(false)}
            onImported={(firstServiceId) => {
              if (firstServiceId) selectService(firstServiceId);
              setTab('dock');
            }}
            onToast={showToast}
          />
        )}
        {projectDrawerOpen && (
          <ProjectDrawer
            open={projectDrawerOpen}
            editingProject={editingProject}
            projectServices={
              editingProject ? services.filter((s) => s.project_id === editingProject.id) : []
            }
            toolchains={toolchains}
            onClose={() => {
              setProjectDrawerOpen(false);
              setEditingProject(null);
            }}
            onSaved={() => {}}
            onToast={showToast}
          />
        )}
        {newServiceDrawerOpen && (
          <NewServiceDrawer
            open={newServiceDrawerOpen}
            projects={projects}
            toolchains={toolchains}
            initialProjectId={newServiceProjectId}
            onClose={() => setNewServiceDrawerOpen(false)}
            onCreated={(sid) => {
              selectService(sid);
              setAggregateIds([]);
              setTab('dock');
            }}
            onToast={showToast}
          />
        )}
      </React.Suspense>

      <SecretDrawer
        open={newSecretOpen}
        onClose={() => setNewSecretOpen(false)}
        onToast={showToast}
      />

      {(tab !== 'dock' || aggregateIds.length > 0) && (
        <LaunchStatus projects={projects} batches={launches} />
      )}
      <Toasts toasts={toasts} onClose={closeToast} />
    </div>
  );
}

import { version as appVersion } from '../package.json';
import { mergeRefreshedSnapshots, type RefreshScheduler } from './utils/refreshSync';
import { useServiceLogs } from './hooks/useServiceLogs';
import { useRailCompact } from './components/NavigationRail';
import { leaveConfig } from './pages/dock/ConfigGuard';
import React from 'react';
import { Search, Layers, FolderPlus, Square } from 'lucide-react';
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
  type Toolchain,
} from './api';
import { TopBar } from './components/TitleBar';
import { Button, Kbd, PanelErrorBoundary } from './components/UiPrimitives';
import { LaunchStatus } from './components/LaunchStatus';
import { DockPage } from './pages/DockPage';
import { applyAppearance, type Appearance } from './utils/appearance';
import { formatShortcut, IS_MAC } from './utils/platform';
import { normalizeLocaleSetting, useI18n, type LocaleSetting } from './i18n';
import { AppSidebar, MobileNav } from './app/AppNavigation';
import {
  NAV_ITEMS,
  readCachedSelectedService,
  readCachedTab,
  readCachedTheme,
  type TabKey,
} from './app/navigation';
import { SecretDrawer } from './app/SecretDrawer';
import { Toast, type ToastState } from './app/Toast';
import { useGlobalShortcuts } from './app/useGlobalShortcuts';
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
  import('./components/Workflows').then((m) => ({ default: m.ServiceSearch })),
);
const Aggregate = React.lazy(() =>
  import('./components/Aggregate').then((m) => ({ default: m.Aggregate })),
);

const LOG_WRAP_KEY = 'ds-log-word-wrap';

function readLogWordWrap(): boolean {
  try {
    return window.localStorage.getItem(LOG_WRAP_KEY) === 'true';
  } catch {
    return false;
  }
}

export function App() {
  const { localeSetting, setLocaleSetting, t } = useI18n();
  const macDesktop = IS_MAC && isTauriRuntime();
  const { compact: railCompact, toggleCompact: toggleRailCompact } = useRailCompact();
  const [tab, changeTab] = React.useState<TabKey>(readCachedTab);
  const setTab = React.useCallback((next: TabKey) => {
    if (next === 'dock') changeTab(next);
    else leaveConfig(() => changeTab(next));
  }, []);
  const [theme, setTheme] = React.useState<'dark' | 'light'>(readCachedTheme);
  // Dock and aggregate views unmount on navigation. Keep their preference here.
  const [wordWrap, setWordWrap] = React.useState(readLogWordWrap);
  React.useEffect(() => {
    try {
      window.localStorage.setItem(LOG_WRAP_KEY, String(wordWrap));
    } catch {
      console.warn('Log wrapping preference is available only for this session.');
    }
  }, [wordWrap]);

  const [overview, setOverview] = React.useState<Overview | null>(null);
  const [projects, setProjects] = React.useState<Project[]>([]);
  const [services, setServices] = React.useState<Service[]>([]);
  const [toolchains, setToolchains] = React.useState<Toolchain[]>([]);
  const [secrets, setSecrets] = React.useState<SecretEntryMeta[]>([]);
  const [settings, setSettings] = React.useState<Settings | null>(null);
  React.useEffect(() => {
    if (!settings) return;
    const media = window.matchMedia('(prefers-color-scheme: light)');
    const root = document.documentElement.dataset;
    const apply = () => {
      root.logTheme = settings.log_theme === 'auto' ? (media.matches ? 'light' : 'dark') : settings.log_theme;
    };
    root.nativeConsole = String(settings.native_console);
    root.logTimestamps = String(settings.log_timestamps);
    apply();
    media.addEventListener('change', apply);
    return () => media.removeEventListener('change', apply);
  }, [settings]);
  const [snapshots, setSnapshots] = React.useState<Record<string, ServiceRuntimeSnapshot>>({});
  const [panel, setPanel] = React.useState<'workflow' | 'search' | null>(null);
  const [aggregateIds, setAggregateIds] = React.useState<string[]>([]);
  const [telemetryByService, setTelemetryByService] = React.useState<
    Record<string, ServiceTelemetryPoint[]>
  >({});
  const [selectedServiceId, setSelectedServiceId] = React.useState<string | null>(
    readCachedSelectedService,
  );
  const [refreshing, setRefreshing] = React.useState(false);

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

  const [toast, setToast] = React.useState<ToastState | null>(null);
  const toastTimer = React.useRef<number | null>(null);

  const showToast = React.useCallback((msg: string, tone: 'ok' | 'error' = 'ok') => {
    setToast({ msg, tone });
    if (toastTimer.current) window.clearTimeout(toastTimer.current);
    toastTimer.current = window.setTimeout(() => setToast(null), 3200);
  }, []);

  React.useEffect(() => {
    try {
      window.localStorage.setItem('ds-active-tab', tab);
    } catch {
      // ignore storage errors
    }
  }, [tab]);

  React.useEffect(() => {
    try {
      if (selectedServiceId) {
        window.localStorage.setItem('ds-selected-service', selectedServiceId);
      } else {
        window.localStorage.removeItem('ds-selected-service');
      }
    } catch {
      // ignore storage errors
    }
  }, [selectedServiceId]);

  React.useLayoutEffect(() => {
    const html = document.documentElement;
    html.classList.remove('dark', 'light');
    html.classList.add(theme);
    try {
      window.localStorage.setItem('ds-theme', theme);
    } catch {
      // ignore storage errors
    }
  }, [theme]);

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
  const { logsByService, handleClearServiceLogs } = useServiceLogs(
    tab === 'dock' ? watchIds.filter((id) => services.some((s) => s.id === id)) : [],
    settings?.log_buffer_lines ?? 3000,
    showToast,
  );

  const refresh = React.useCallback(
    async (kinds: Set<string>) => {
      const full = kinds.has('all') || kinds.has('tray_refresh') || !validIds.current;
      const need = (...keys: string[]) => full || keys.some((key) => kinds.has(key));
      if (full) setRefreshing(true);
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
          setTheme(cfg.theme === 'dark' ? 'dark' : 'light');
          if (cfg.locale) {
            setLocaleSetting(normalizeLocaleSetting(cfg.locale));
          }
        }
      } catch (err) {
        if (mountedRef.current) {
          showToast(err instanceof Error ? err.message : t('app.loadFailed'), 'error');
        }
      } finally {
        if (mountedRef.current && full) setRefreshing(false);
      }
    },
    [showToast, setLocaleSetting, t],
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

  useGlobalShortcuts({ setTab, setPanel, fetchAll, openImportDrawer });

  async function handleToggleTheme(next?: 'dark' | 'light') {
    const target = next ?? (theme === 'dark' ? 'light' : 'dark');
    setTheme(target);
    try {
      await api.updateSettings({ theme: target });
    } catch {
      // ignore
    }
  }

  async function handleChangeLocale(next: LocaleSetting) {
    setLocaleSetting(next);
    setSettings((prev) => (prev ? { ...prev, locale: next } : prev));
    try {
      await api.updateSettings({ locale: next });
      fetchAll();
    } catch (err) {
      showToast(err instanceof Error ? err.message : t('app.localeSaveFailed'), 'error');
      fetchAll();
    }
  }

  async function handleChangeAppearance(patch: Partial<Appearance>) {
    setSettings((prev) => (prev ? { ...prev, ...patch } : prev));
    try {
      await api.updateSettings(patch);
    } catch (err) {
      showToast(err instanceof Error ? err.message : t('app.fontSaveFailed'), 'error');
      fetchAll();
    }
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

  const { runningCount, totalMemoryMb } = React.useMemo(() => {
    let n = 0;
    let mem = 0;
    for (const s of Object.values(snapshots)) {
      if (s.status === 'running' || s.status === 'starting') {
        n += 1;
        if (s.memory_mb) mem += s.memory_mb;
      }
    }
    return { runningCount: n, totalMemoryMb: Math.round(mem * 10) / 10 };
  }, [snapshots]);

  const activeNav = NAV_ITEMS.find((n) => n.key === tab) ?? NAV_ITEMS[0];
  const showTopImport = (tab === 'dock' && projects.length > 0) || tab === 'overview';
  function selectService(id: string | null) {
    if (id !== selectedServiceId) leaveConfig(() => setSelectedServiceId(id));
  }
  const panelProps = {
    projects,
    services,
    snapshots,
    toast: showToast,
    selected: selectedServiceId,
    close: () => setPanel(null),
    openLogs: (ids: string[]) => {
      setTab('dock');
      leaveConfig(() => setAggregateIds(ids));
      setPanel(null);
    },
    jump: (id: string) => {
      setTab('dock');
      setAggregateIds([]);
      selectService(id);
      setPanel(null);
    },
  };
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
        <Button size="xs" onClick={() => setPanel('workflow')}>
          <Layers className="h-3.5 w-3.5" />
          {t('topbar.workflow')}
        </Button>
      )}
      {runningCount > 0 && (
        <Button size="xs" variant="stop" onClick={handleStopAllServices}>
          <Square className="h-2.5 w-2.5 fill-current" />
          {t('topbar.stopAll', { count: runningCount })}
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
        runningCount={runningCount}
        totalMemoryMb={totalMemoryMb}
        serviceCount={services.length}
        jdkCount={jdks.length}
        version={overview?.app_version ?? appVersion}
      />

      {/* Right main cabin */}
      <div className="flex min-h-0 min-w-0 flex-1 flex-col">
        <TopBar
          title={t(activeNav.labelKey)}
          subtitle={t(activeNav.subtitleKey)}
          actions={topBarActions}
          theme={theme}
          refreshing={refreshing}
          railCompact={railCompact}
          onToggleRail={toggleRailCompact}
          onToggleTheme={() => handleToggleTheme()}
          onRefresh={fetchAll}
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
                    wordWrap={wordWrap}
                    services={services.filter((s) => aggregateIds.includes(s.id))}
                    logs={logsByService}
                    close={() => setAggregateIds([])}
                    limit={settings?.log_buffer_lines ?? 3000}
                  />
                )}
                {tab === 'dock' && !aggregateIds.length && (
                  <DockPage
                    wordWrap={wordWrap}
                    setWordWrap={setWordWrap}
                    projects={projects}
                    services={services}
                    toolchains={toolchains}
                    secrets={secrets}
                    snapshots={snapshots}
                    logsByService={logsByService}
                    telemetryByService={telemetryByService}
                    logBufferLimit={settings?.log_buffer_lines ?? 3000}
                    selectedServiceId={selectedServiceId}
                    onSelectService={selectService}
                    onOpenWorkflow={() => setPanel('workflow')}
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
                    toolchains={toolchains}
                    snapshots={snapshots}
                    telemetryByService={telemetryByService}
                    onOpenImport={() => openImportDrawer(null)}
                    onDetectToolchains={handleDetectToolchains}
                    onClearActivity={handleClearActivity}
                    onNavigate={setTab}
                    onSelectServiceAndGoDock={(sid) => {
                      if (sid) setSelectedServiceId(sid);
                      setAggregateIds([]);
                      setTab('dock');
                    }}
                    onToast={showToast}
                  />
                )}
                {tab === 'ports' && (
                  <PortsPage
                    onSelectServiceAndGoDock={(sid) => {
                      setSelectedServiceId(sid);
                      setAggregateIds([]);
                      setTab('dock');
                    }}
                    onToast={showToast}
                  />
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
                    theme={theme}
                    localeSetting={localeSetting}
                    onChangeTheme={handleToggleTheme}
                    onChangeLocale={handleChangeLocale}
                    onChangeAppearance={handleChangeAppearance}
                    onSaved={fetchAll}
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
        {panel === 'workflow' && <WorkflowDrawer {...panelProps} />}
        {panel === 'search' && <ServiceSearch {...panelProps} />}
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
            jdks={jdks}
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

      <LaunchStatus projects={projects} />
      {toast && <Toast toast={toast} onClose={() => setToast(null)} />}
    </div>
  );
}

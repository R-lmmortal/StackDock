import { useServiceLogs } from './hooks/useServiceLogs';
import { NavigationRail, useRailCompact } from './components/NavigationRail';
import { leaveConfig } from './pages/dock/ConfigGuard';
import React from 'react';
import {
  Cpu,
  Search,
  Layers,
  FolderPlus,
  LayoutGrid,
  Radio,
  SlidersHorizontal,
  Square,
  Terminal,
  X,
} from 'lucide-react';
import {
  api,
  isTauriRuntime,
  subscribeProjectStartFailed,
  subscribeServiceMetrics,
  subscribeServiceStatus,
  subscribeStateChanged,
  type Overview,
  type Project,
  type SecretEntryMeta,
  type Service,
  type ServiceRuntimeSnapshot,
  type ServiceTelemetryPoint,
  type Settings,
  type Toolchain,
} from './api';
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
import { TopBar } from './components/TitleBar';
import {
  Button,
  FieldLabel,
  inputClass,
  Kbd,
  PanelErrorBoundary,
  SlideDrawer,
  StatusDot,
} from './components/UiPrimitives';
import { LaunchStatus } from './components/LaunchStatus';
import { DockPage } from './pages/DockPage';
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
import { applyAppearance, type Appearance } from './utils/appearance';
import { formatShortcut, IS_MAC } from './utils/platform';
import { normalizeLocaleSetting, useI18n, type LocaleSetting, type MessageKey } from './i18n';

const WorkflowDrawer = React.lazy(() =>
  import('./components/Workflows').then((m) => ({ default: m.WorkflowDrawer })),
);
const ServiceSearch = React.lazy(() =>
  import('./components/Workflows').then((m) => ({ default: m.ServiceSearch })),
);
const Aggregate = React.lazy(() =>
  import('./components/Aggregate').then((m) => ({ default: m.Aggregate })),
);

type TabKey = 'dock' | 'overview' | 'ports' | 'toolchains' | 'settings';

const NAV_ITEMS: Array<{
  key: TabKey;
  labelKey: MessageKey;
  shortLabelKey: MessageKey;
  shortcut: string;
  subtitleKey: MessageKey;
  icon: React.ComponentType<{ className?: string }>;
}> = [
  {
    key: 'dock',
    labelKey: 'nav.dock',
    shortLabelKey: 'nav.dockShort',
    shortcut: '1',
    subtitleKey: 'nav.dockSubtitle',
    icon: Terminal,
  },
  {
    key: 'overview',
    labelKey: 'nav.overview',
    shortLabelKey: 'nav.overviewShort',
    shortcut: '2',
    subtitleKey: 'nav.overviewSubtitle',
    icon: LayoutGrid,
  },
  {
    key: 'ports',
    labelKey: 'nav.ports',
    shortLabelKey: 'nav.portsShort',
    shortcut: '3',
    subtitleKey: 'nav.portsSubtitle',
    icon: Radio,
  },
  {
    key: 'toolchains',
    labelKey: 'nav.toolchains',
    shortLabelKey: 'nav.toolchainsShort',
    shortcut: '4',
    subtitleKey: 'nav.toolchainsSubtitle',
    icon: Cpu,
  },
  {
    key: 'settings',
    labelKey: 'nav.settings',
    shortLabelKey: 'nav.settingsShort',
    shortcut: '5',
    subtitleKey: 'nav.settingsSubtitle',
    icon: SlidersHorizontal,
  },
];

function readCachedTheme(): 'dark' | 'light' {
  try {
    const cached = window.localStorage.getItem('ds-theme');
    if (cached === 'light' || cached === 'dark') return cached;
  } catch {
    // ignore storage access errors
  }
  return 'dark';
}

function readCachedTab(): TabKey {
  try {
    const cached = window.localStorage.getItem('ds-active-tab');
    if (
      cached === 'dock' ||
      cached === 'overview' ||
      cached === 'ports' ||
      cached === 'toolchains' ||
      cached === 'settings'
    ) {
      return cached;
    }
  } catch {
    // ignore storage access errors
  }
  return 'dock';
}

function readCachedSelectedService(): string | null {
  try {
    return window.localStorage.getItem('ds-selected-service') || null;
  } catch {
    return null;
  }
}

function BrandGlyph() {
  return (
    <img
      src="/icon.png"
      alt="StackDock"
      width={26}
      height={26}
      draggable={false}
      data-tauri-drag-region
      className="h-[26px] w-[26px] shrink-0 select-none"
    />
  );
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

  const [overview, setOverview] = React.useState<Overview | null>(null);
  const [projects, setProjects] = React.useState<Project[]>([]);
  const [services, setServices] = React.useState<Service[]>([]);
  const [toolchains, setToolchains] = React.useState<Toolchain[]>([]);
  const [secrets, setSecrets] = React.useState<SecretEntryMeta[]>([]);
  const [settings, setSettings] = React.useState<Settings | null>(null);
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
  const refreshVersion = React.useRef(0);
  const latestStatus = React.useRef(new Map<string, ServiceRuntimeSnapshot>());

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
  const [secretKey, setSecretKey] = React.useState('');
  const [secretLabel, setSecretLabel] = React.useState('');
  const [secretValue, setSecretValue] = React.useState('');
  const [secretKeyError, setSecretKeyError] = React.useState('');
  const [secretValueError, setSecretValueError] = React.useState('');

  const [toast, setToast] = React.useState<{ msg: string; tone: 'ok' | 'error' } | null>(null);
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
      const version = ++refreshVersion.current;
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
        if (version !== refreshVersion.current) return;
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
          setSnapshots((prev) => {
            const base = snaps ? Object.fromEntries(snaps.map((s) => [s.service_id, s])) : prev;
            return Object.fromEntries(
              Object.entries({ ...base, ...Object.fromEntries(statusUpdates) }).filter(([id]) =>
                ids.has(id),
              ),
            );
          });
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
        showToast(err instanceof Error ? err.message : t('app.loadFailed'), 'error');
      } finally {
        if (version === refreshVersion.current) setRefreshing(false);
      }
    },
    [showToast, setLocaleSetting, t],
  );
  const fetchAll = React.useCallback(() => refresh(new Set(['all'])), [refresh]);

  React.useEffect(() => {
    const unlisten = subscribeProjectStartFailed((message) => showToast(message, 'error'));
    return () => {
      unlisten.then((fn) => fn());
    };
  }, [showToast]);

  React.useEffect(() => {
    let cancelled = false;
    let unlistenState: (() => void) | null = null;
    let unlistenStatus: (() => void) | null = null;
    const pending = new Set<string>();
    let timer: number | undefined;
    let loading = false;
    async function drain() {
      timer = undefined;
      if (loading || cancelled) return;
      loading = true;
      const keys = new Set(pending);
      pending.clear();
      await refresh(keys);
      loading = false;
      if (pending.size && !cancelled) schedule();
    }
    function schedule() {
      if (!timer && !loading) timer = window.setTimeout(drain, 80);
    }
    let unlistenMetrics: (() => void) | null = null;

    subscribeStateChanged((kind) => {
      if (!cancelled) {
        pending.add(kind);
        schedule();
      }
    }).then((fn) => {
      if (cancelled) fn();
      else unlistenState = fn;
    });

    subscribeServiceStatus((snap) => {
      if (cancelled || (validIds.current && !validIds.current.has(snap.service_id))) return;
      latestStatus.current.set(snap.service_id, snap);
      setSnapshots((prev) => {
        const existing = prev[snap.service_id];
        const merged =
          snap.log_stats || snap.status === 'starting' || !existing?.log_stats
            ? snap
            : { ...snap, log_stats: existing.log_stats };
        return { ...prev, [snap.service_id]: merged };
      });
      if (snap.status === 'starting') {
        setTelemetryByService((prev) => ({ ...prev, [snap.service_id]: [] }));
      }
    }).then((fn) => {
      if (cancelled) fn();
      else unlistenStatus = fn;
    });

    subscribeServiceMetrics((points) => {
      points = points.filter((pt) => !validIds.current || validIds.current.has(pt.service_id));
      if (cancelled || points.length === 0) return;
      setSnapshots((prev) => {
        const next = { ...prev };
        let changed = false;
        for (const pt of points) {
          const cur = next[pt.service_id];
          if (cur) {
            next[pt.service_id] = {
              ...cur,
              memory_mb: pt.memory_mb,
              cpu_percent: pt.cpu_percent,
              process_count: pt.process_count,
              stale_kind: pt.stale_kind,
              stale_reason: pt.stale_reason,
              log_stats: pt.log_stats,
            };
            changed = true;
          }
        }
        return changed ? next : prev;
      });
      setTelemetryByService((prev) => {
        const next = { ...prev };
        for (const pt of points) {
          const cur = next[pt.service_id] ?? [];
          const appended = [
            ...cur,
            {
              ts: pt.ts || new Date().toISOString(),
              memory_mb: pt.memory_mb ?? 0,
              cpu_percent: pt.cpu_percent ?? 0,
              process_count: pt.process_count,
            },
          ];
          next[pt.service_id] =
            appended.length > 60 ? appended.slice(appended.length - 60) : appended;
        }
        return next;
      });
    }).then((fn) => {
      if (cancelled) fn();
      else unlistenMetrics = fn;
    });

    fetchAll();

    return () => {
      cancelled = true;
      if (unlistenState) unlistenState();
      if (unlistenStatus) unlistenStatus();
      window.clearTimeout(timer);
      if (unlistenMetrics) unlistenMetrics();
    };
  }, [fetchAll]);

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

  const openCreateSecret = React.useCallback(() => {
    setSecretKey('');
    setSecretLabel('');
    setSecretValue('');
    setSecretKeyError('');
    setSecretValueError('');
    setNewSecretOpen(true);
  }, []);

  // Global keyboard shortcuts
  React.useEffect(() => {
    const onKeyDown = (e: KeyboardEvent) => {
      if (!e.ctrlKey && !e.metaKey) return;
      if (e.shiftKey || e.altKey) return;

      const idx = ['1', '2', '3', '4', '5'].indexOf(e.key);
      if (idx >= 0 && NAV_ITEMS[idx]) {
        e.preventDefault();
        setTab(NAV_ITEMS[idx].key);
        return;
      }
      if (e.key.toLowerCase() === 'k') {
        e.preventDefault();
        setPanel('search');
        return;
      }
      if (e.key === ',') {
        e.preventDefault();
        setTab('settings');
        return;
      }
      if (e.key.toLowerCase() === 'r') {
        e.preventDefault();
        fetchAll();
        return;
      }
      if (e.key.toLowerCase() === 'o') {
        e.preventDefault();
        openImportDrawer(null);
      }
    };
    window.addEventListener('keydown', onKeyDown);
    return () => window.removeEventListener('keydown', onKeyDown);
  }, [fetchAll, openImportDrawer, setTab]);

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

  async function handleSaveSecret(e: React.FormEvent) {
    e.preventDefault();
    const cleanKey = secretKey.trim();
    let hasErr = false;
    if (!cleanKey) {
      setSecretKeyError(t('secretDrawer.keyRequired'));
      hasErr = true;
    } else if (!/^[A-Za-z0-9_.:-]+$/.test(cleanKey)) {
      setSecretKeyError(t('secretDrawer.keyInvalid'));
      hasErr = true;
    } else {
      setSecretKeyError('');
    }

    if (!secretValue) {
      setSecretValueError(t('secretDrawer.valueRequired'));
      hasErr = true;
    } else {
      setSecretValueError('');
    }
    if (hasErr) return;

    try {
      const saved = await api.saveSecret({
        key: cleanKey,
        label: secretLabel,
        value: secretValue,
      });
      setNewSecretOpen(false);
      showToast(
        saved.backend === 'os-keyring'
          ? t('app.secretSavedKeyring')
          : t('app.secretSavedFallback'),
      );
    } catch (err) {
      showToast(err instanceof Error ? err.message : t('app.secretSaveFailed'), 'error');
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
      <NavigationRail compact={railCompact} onToggleCompact={toggleRailCompact}>
        <div
          data-tauri-drag-region
          className="rail-brand flex h-11 shrink-0 items-center gap-2.5 px-3.5"
        >
          <BrandGlyph />
          <div data-tauri-drag-region className="min-w-0">
            <div
              data-tauri-drag-region
              className="truncate text-sm font-semibold tracking-[-0.01em] leading-tight text-[var(--ds-fg)]"
            >
              StackDock
            </div>
          </div>
        </div>

        <nav aria-label={t('nav.primary')} className="flex-1 space-y-1 px-2.5 pt-1.5">
          {NAV_ITEMS.map((item) => {
            const Icon = item.icon;
            const active = tab === item.key;
            const label = t(item.labelKey);
            const showLivePill = item.key === 'dock' && runningCount > 0;
            return (
              <button
                key={item.key}
                aria-current={active ? 'page' : undefined}
                type="button"
                title={`${label} (${formatShortcut(item.shortcut)})`}
                onClick={() => setTab(item.key)}
                style={active ? { boxShadow: 'var(--ds-nav-active-shadow)' } : undefined}
                className={`group flex h-[34px] w-full items-center justify-between rounded-md px-2.5 text-sm font-medium active:scale-[0.98] transition-[transform,background-color,color] duration-150 cursor-pointer ${
                  active
                    ? 'app-nav-active bg-[var(--ds-nav-active)] text-[var(--ds-fg)]'
                    : 'text-[var(--ds-fg-2)] [@media(hover:hover)]:hover:bg-[var(--ds-hover)] [@media(hover:hover)]:hover:text-[var(--ds-fg)]'
                }`}
              >
                <span className="flex min-w-0 items-center gap-2.5">
                  <Icon
                    className={`h-[15px] w-[15px] shrink-0 transition-opacity duration-150 ${
                      active
                        ? 'text-[var(--ds-accent-text)] opacity-100'
                        : 'opacity-72 group-hover:opacity-100'
                    }`}
                  />
                  <span className="truncate">{label}</span>
                </span>

                {showLivePill && (
                  <span className="nav-live-pill inline-flex h-[18px] min-w-[20px] items-center justify-center rounded-full bg-[var(--ds-ok-soft)] px-1.5 tabular-nums font-mono-code text-2xs font-semibold text-[var(--ds-ok-text)]">
                    {runningCount}
                  </span>
                )}
              </button>
            );
          })}
        </nav>

        {/* Quiet sidebar status footer */}
        <div className="rail-status-footer p-2.5">
          <div className="shadow-[var(--ds-card-shadow)] rounded-lg bg-[var(--ds-card-bg)] px-3 py-2.5 ring-1 ring-inset ring-[var(--ds-hairline)]">
            <div className="flex items-center justify-between gap-2">
              <span className="flex items-center gap-2 whitespace-nowrap text-xs font-medium text-[var(--ds-fg)]">
                <StatusDot tone={runningCount > 0 ? 'ok' : 'muted'} pulse={runningCount > 0} />
                {runningCount > 0
                  ? t('sidebar.runningCount', { count: runningCount })
                  : t('sidebar.engineReady')}
              </span>
              <span className="tabular-nums font-mono-code text-2xs text-[var(--ds-fg-3)]">
                v{overview?.app_version ?? '0.2.0'}
              </span>
            </div>
            <div className="mt-1.5 flex items-center justify-between text-2xs text-[var(--ds-fg-3)]">
              <span className="tabular-nums font-mono-code">
                {totalMemoryMb > 0
                  ? `${totalMemoryMb >= 100 ? Math.round(totalMemoryMb) : totalMemoryMb.toFixed(1)} MB`
                  : t('sidebar.servicesCount', { count: services.length })}
              </span>
              <span className="tabular-nums font-mono-code">{jdks.length} JDK</span>
            </div>
          </div>
        </div>
      </NavigationRail>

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
      <nav
        aria-label={t('nav.mobile')}
        className="grid h-13 shrink-0 grid-cols-5 gap-1 border-t border-[var(--ds-hairline)] bg-[var(--ds-shell)] px-2 py-1.5 md:hidden"
      >
        {NAV_ITEMS.map((item) => {
          const Icon = item.icon;
          const active = tab === item.key;
          return (
            <button
              key={item.key}
              type="button"
              onClick={() => setTab(item.key)}
              style={active ? { boxShadow: 'var(--ds-nav-active-shadow)' } : undefined}
              className={`flex flex-col items-center justify-center gap-0.5 rounded-md text-2xs font-medium active:scale-95 transition-[transform,background-color,color] duration-150 cursor-pointer ${
                active ? 'bg-[var(--ds-nav-active)] text-[var(--ds-fg)]' : 'text-[var(--ds-fg-3)]'
              }`}
            >
              <Icon className="h-4 w-4" />
              <span>{t(item.shortLabelKey)}</span>
            </button>
          );
        })}
      </nav>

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

      <SlideDrawer
        open={newSecretOpen}
        title={t('secretDrawer.title')}
        subtitle={t('secretDrawer.subtitle')}
        onClose={() => setNewSecretOpen(false)}
      >
        <form noValidate onSubmit={handleSaveSecret} className="space-y-4">
          <FieldLabel label={t('secretDrawer.keyLabel')} hint={t('secretDrawer.keyHint')} error={secretKeyError}>
            <input
              required
              autoFocus
              value={secretKey}
              onChange={(e) => {
                setSecretKey(e.target.value);
                if (secretKeyError) setSecretKeyError('');
              }}
              placeholder={t('secretDrawer.keyPlaceholder')}
              className={`${inputClass} font-mono-code`}
            />
          </FieldLabel>

          <FieldLabel label={t('secretDrawer.labelField')} hint={t('common.optional')}>
            <input
              value={secretLabel}
              onChange={(e) => setSecretLabel(e.target.value)}
              placeholder={t('secretDrawer.labelPlaceholder')}
              className={inputClass}
            />
          </FieldLabel>

          <FieldLabel label={t('secretDrawer.valueLabel')} hint={t('secretDrawer.valueHint')} error={secretValueError}>
            <input
              required
              type="password"
              value={secretValue}
              onChange={(e) => {
                setSecretValue(e.target.value);
                if (secretValueError) setSecretValueError('');
              }}
              placeholder="••••••••"
              className={`${inputClass} font-mono-code`}
            />
          </FieldLabel>

          <div className="flex justify-end gap-2 border-t border-[var(--ds-hairline)] pt-4">
            <Button type="button" variant="secondary" onClick={() => setNewSecretOpen(false)}>
              {t('common.cancel')}
            </Button>
            <Button type="submit" variant="primary">
              {t('secretDrawer.submit')}
            </Button>
          </div>
        </form>
      </SlideDrawer>

      <LaunchStatus projects={projects} />
      {/* Refined floating toast */}
      {toast && (
        <div
          role="status"
          className={`mac-glass shadow-[var(--ds-workspace-shadow)] animate-toast-in fixed right-5 bottom-16 z-50 flex items-center gap-2.5 rounded-lg border px-3.5 py-2.5 text-sm font-medium md:bottom-5 ${
            toast.tone === 'error'
              ? 'border-[var(--ds-danger)]/35 text-[var(--ds-danger-text)]'
              : 'border-[var(--ds-hairline-strong)] text-[var(--ds-fg)]'
          }`}
        >
          <StatusDot tone={toast.tone === 'error' ? 'danger' : 'ok'} />
          <span>{toast.msg}</span>
          <button
            type="button"
            onClick={() => setToast(null)}
            aria-label={t('common.close')}
            className="ml-1 rounded-full p-0.5 text-[var(--ds-fg-3)] [@media(hover:hover)]:hover:text-[var(--ds-fg)] cursor-pointer"
          >
            <X className="h-3.5 w-3.5" />
          </button>
        </div>
      )}
    </div>
  );
}

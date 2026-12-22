import { dockActions } from './actions';
import { useLogNavigation } from './useLogNavigation';
import { useGitBranches } from './useGitBranches';
import { leaveConfig } from './ConfigGuard';
import React from 'react';
import {
  type LaunchProgress,
  type LogEntry,
  type Project,
  type SecretEntryMeta,
  type Service,
  type ServiceRuntimeSnapshot,
  type ServiceTelemetryPoint,
  type Toolchain,
} from '../../api';
import { formatLogTime } from '../../components/LogViewport';
import { stripAnsiCodes } from '../../utils/ansi';
import { nextError } from './layout';
import { shortJdkBadge, resolveJdkForDisplay } from './labels';
import { failureLine } from '../../utils/diagnostics';
import { isUp, launchPhase } from '../../utils/launch';
import { useI18n } from '../../i18n';
import { readStored, writeStored } from '../../utils/storage';

const COLLAPSED_KEY = 'ds-collapsed-projects';
const WRAP_KEY = 'ds-log-wrap';

function readCollapsed(): Record<string, boolean> {
  try {
    const ids: unknown = JSON.parse(readStored(COLLAPSED_KEY) ?? '[]');
    return Array.isArray(ids) ? Object.fromEntries(ids.map((id) => [String(id), true])) : {};
  } catch {
    return {};
  }
}

export function useDockState({
  projects,
  services,
  toolchains,
  secrets,
  snapshots,
  launches,
  logsByService,
  evictedLogs,
  failureTarget,
  onFailureShown,
  onShowFailure,
  telemetryByService,
  logBufferLimit,
  selectedServiceId,
  onOpenWorkflow,
  onSelectService,
  onOpenImport,
  onOpenBundleImport,
  onOpenNewProject,
  onOpenEditProject,
  onOpenNewService,
  onDetectToolchains,
  onClearServiceLogs,
  onToast,
}: {
  projects: Project[];
  services: Service[];
  toolchains: Toolchain[];
  secrets: SecretEntryMeta[];
  snapshots: Record<string, ServiceRuntimeSnapshot>;
  launches: LaunchProgress[];
  logsByService: Record<string, LogEntry[]>;
  evictedLogs: Record<string, boolean>;
  failureTarget: string | null;
  onFailureShown: () => void;
  onShowFailure: (serviceId: string) => void;
  telemetryByService: Record<string, ServiceTelemetryPoint[]>;
  logBufferLimit: number;
  selectedServiceId: string | null;
  onOpenWorkflow: () => void;
  onSelectService: (serviceId: string | null) => void;
  onOpenImport: (projectId?: string | null) => void;
  onOpenBundleImport: () => void;
  onOpenNewProject: () => void;
  onOpenEditProject: (project: Project) => void;
  onOpenNewService: (projectId?: string | null) => void;
  onDetectToolchains: () => void;
  onClearServiceLogs: (serviceId: string) => void;
  onToast: (msg: string, tone?: 'ok' | 'error') => void;
}) {
  const { t, locale } = useI18n();
  const [treeQuery, setTreeQuery] = React.useState('');
  const [collapsed, setCollapsed] = React.useState(readCollapsed);
  React.useEffect(
    () =>
      writeStored(
        COLLAPSED_KEY,
        JSON.stringify(Object.keys(collapsed).filter((id) => collapsed[id])),
      ),
    [collapsed],
  );
  const [detailTab, changeDetailTab] = React.useState<'overview' | 'logs' | 'monitor' | 'config'>(
    () => {
      try {
        const cached = window.localStorage.getItem('ds-detail-tab');
        if (
          cached === 'overview' ||
          cached === 'logs' ||
          cached === 'monitor' ||
          cached === 'config'
        ) {
          return cached;
        }
      } catch {
        // ignore storage access errors
      }
      return 'logs';
    },
  );
  React.useEffect(() => {
    try {
      window.localStorage.setItem('ds-detail-tab', detailTab);
    } catch {
      // ignore storage access errors
    }
  }, [detailTab]);
  const [ctxMenu, setCtxMenu] = React.useState<{
    x: number;
    y: number;
    service: Service;
  } | null>(null);

  React.useEffect(() => {
    if (!ctxMenu) return;
    const close = () => setCtxMenu(null);
    const onKey = (e: KeyboardEvent) => {
      if (e.key === 'Escape') close();
    };
    window.addEventListener('mousedown', close);
    window.addEventListener('scroll', close, true);
    window.addEventListener('keydown', onKey);
    return () => {
      window.removeEventListener('mousedown', close);
      window.removeEventListener('scroll', close, true);
      window.removeEventListener('keydown', onKey);
    };
  }, [ctxMenu]);

  // Log terminal controls
  const [levelFilter, setLevelFilter] = React.useState<'all' | 'error' | 'warn'>('all');
  const [logSearch, setLogSearch] = React.useState('');
  const [wordWrap, setWordWrap] = React.useState(() => readStored(WRAP_KEY) !== 'false');
  React.useEffect(() => writeStored(WRAP_KEY, String(wordWrap)), [wordWrap]);

  const [nowMs, setNowMs] = React.useState(() => Date.now());
  const jdks = React.useMemo(() => toolchains.filter((t) => t.kind === 'jdk'), [toolchains]);

  const selectedService = React.useMemo(
    () => services.find((s) => s.id === selectedServiceId) ?? services[0] ?? null,
    [services, selectedServiceId],
  );

  React.useEffect(() => {
    if (!selectedServiceId && services[0]) {
      onSelectService(services[0].id);
    } else if (
      selectedServiceId &&
      services.length > 0 &&
      !services.some((s) => s.id === selectedServiceId)
    ) {
      onSelectService(services[0]?.id ?? null);
    }
  }, [selectedServiceId, services, onSelectService]);

  const selectedProject = React.useMemo(
    () => (selectedService ? projects.find((p) => p.id === selectedService.project_id) : undefined),
    [selectedService, projects],
  );

  const branches = useGitBranches(services);
  const selectedSnap: ServiceRuntimeSnapshot | undefined = selectedService
    ? snapshots[selectedService.id]
    : undefined;
  const isSelectedRunning =
    selectedSnap?.status === 'running' || selectedSnap?.status === 'starting';

  const batchByProject = React.useMemo(
    () => new Map(launches.map((batch) => [batch.project_id, batch])),
    [launches],
  );
  const phaseOf = (service: Service) =>
    launchPhase(service, snapshots[service.id], batchByProject.get(service.project_id), nowMs);
  const ticking =
    isSelectedRunning || services.some((s) => isUp(snapshots[s.id]) && phaseOf(s) !== null);
  // Snapshots are a dependency so that a new state is never judged by an old clock.
  React.useEffect(() => setNowMs(Date.now()), [snapshots, selectedService?.id]);
  React.useEffect(() => {
    if (!ticking) return;
    const id = window.setInterval(() => setNowMs(Date.now()), 1000);
    return () => window.clearInterval(id);
  }, [ticking]);

  const rawLogs = React.useMemo(
    () => (selectedService ? (logsByService[selectedService.id] ?? []) : []),
    [logsByService, selectedService],
  );

  const filteredLogs = React.useMemo(() => {
    const q = logSearch.trim().toLowerCase();
    if (!q && levelFilter === 'all') return rawLogs;
    return rawLogs.filter((entry) => {
      if (levelFilter === 'error' && entry.level !== 'error') return false;
      if (levelFilter === 'warn' && entry.level !== 'warn' && entry.level !== 'error') {
        return false;
      }
      if (!q) return true;
      return stripAnsiCodes(entry.text).toLowerCase().includes(q);
    });
  }, [rawLogs, levelFilter, logSearch]);

  const errorCount = React.useMemo(
    () => rawLogs.reduce((acc, e) => acc + (e.level === 'error' ? 1 : 0), 0),
    [rawLogs],
  );

  const logNav = useLogNavigation(filteredLogs, {
    active: detailTab === 'logs',
    service: selectedService?.id,
    levelFilter,
    logSearch,
  });

  function stepError(direction: 1 | -1) {
    const seq = nextError(rawLogs, logNav.targetSeq ?? null, direction);
    if (seq === null) return;
    // Shown among the lines around it, so any filter is dropped.
    setLogSearch('');
    setLevelFilter('all');
    logNav.jump(seq);
  }

  // The buffer arrives in several parts, so wait until it is complete before looking for the cause.
  const showingFailure = failureTarget !== null && failureTarget === selectedService?.id;
  const { jump } = logNav;
  React.useEffect(() => {
    if (!showingFailure) return;
    changeDetailTab('logs');
    setLogSearch('');
    setLevelFilter('all');
  }, [showingFailure]);
  const selectedStatus = selectedSnap?.status ?? 'stopped';
  React.useEffect(() => {
    if (!showingFailure || !rawLogs.length) return;
    const timer = window.setTimeout(() => {
      const seq = failureLine(rawLogs, selectedStatus);
      if (seq !== null) jump(seq);
      onFailureShown();
    }, 150);
    return () => window.clearTimeout(timer);
    // The callback only clears the target, so its identity does not matter.
  }, [showingFailure, rawLogs, selectedStatus, jump]);

  const filteredGroups = React.useMemo(() => {
    const q = treeQuery.trim().toLowerCase();
    return projects
      .map((project) => {
        const projServices = services.filter((s) => s.project_id === project.id);
        if (!q) return { project, services: projServices, all: projServices };
        const projMatches = project.name.toLowerCase().includes(q);
        const matchingServices = projMatches
          ? projServices
          : projServices.filter(
              (s) =>
                s.name.toLowerCase().includes(q) ||
                s.module_name.toLowerCase().includes(q) ||
                s.command.toLowerCase().includes(q),
            );
        if (!projMatches && matchingServices.length === 0) return null;
        return { project, services: matchingServices, all: projServices };
      })
      .filter((x) => x !== null);
  }, [projects, services, treeQuery]);

  function buildPlainLogDump(): string {
    return filteredLogs.map((e) => `[${formatLogTime(e.ts)}] ${stripAnsiCodes(e.text)}`).join('\n');
  }

  const selectedJdkInfo =
    selectedService && selectedService.kind.startsWith('java_')
      ? resolveJdkForDisplay(selectedService, selectedProject, jdks)
      : null;

  const inheritedJdk = React.useMemo(() => {
    void locale;
    if (!selectedService || !selectedService.kind.startsWith('java_')) return '';
    if (selectedProject?.default_jdk_id) {
      const tc = jdks.find((j) => j.id === selectedProject.default_jdk_id);
      if (tc) return t('jdk.defaultPrefix', { badge: shortJdkBadge(tc) });
    }
    const def = jdks.find((j) => j.is_default);
    if (def) return t('jdk.globalPrefix', { badge: shortJdkBadge(def) });
    return t('jdk.systemPath');
  }, [selectedService, selectedProject, jdks, t, locale]);

  function setDetailTab(next: typeof detailTab) {
    if (detailTab !== next) leaveConfig(() => changeDetailTab(next));
  }
  const actions = dockActions({
    onToast,
    snapshots,
    rawLogs,
    buildPlainLogDump,
    selectedId: selectedService?.id,
    showLogs: () => {
      changeDetailTab('logs');
      logNav.setFollow(true);
    },
  });
  const activeUrls = selectedSnap?.detected_urls ?? [];

  return {
    secrets,
    snapshots,
    branches,
    batchByProject,
    phaseOf,
    onShowFailure,
    stepError,
    logsEvicted: Boolean(selectedService && evictedLogs[selectedService.id]),
    telemetryByService,
    logBufferLimit,
    onOpenWorkflow,
    onSelectService,
    onOpenImport,
    onOpenBundleImport,
    onOpenNewProject,
    onOpenEditProject,
    onOpenNewService,
    onDetectToolchains,
    onClearServiceLogs,
    onToast,
    jdks,
    toolchains,
    selectedService,
    selectedProject,
    selectedSnap,
    isSelectedRunning,
    rawLogs,
    filteredLogs,
    errorCount,
    filteredGroups,
    buildPlainLogDump,
    ...actions,
    selectedJdkInfo,
    inheritedJdk,
    activeUrls,
    treeQuery,
    setTreeQuery,
    collapsed,
    setCollapsed,
    detailTab,
    setDetailTab,
    ctxMenu,
    setCtxMenu,
    levelFilter,
    setLevelFilter,
    logSearch,
    setLogSearch,
    wordWrap,
    setWordWrap,
    logNav,
    stickBottom: logNav.follow,
    setStickBottom: logNav.setFollow,
    nowMs,
  };
}
export type DockState = ReturnType<typeof useDockState>;

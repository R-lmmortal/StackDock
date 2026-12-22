import type React from 'react';
import type { DockState } from './useDockState';
import { ServiceRow } from './ServiceRow';
import { BranchLabel } from './BranchLabel';
import { sharedBranch } from '../../utils/branches';
import { isUp, launchCount } from '../../utils/launch';
import {
  ChevronDown,
  ChevronRight,
  FileUp,
  ListOrdered,
  Play,
  Plus,
  RefreshCw,
  Search,
  Settings2,
  Square,
  X,
} from 'lucide-react';
import { useI18n } from '../../i18n';

export function ServiceTree(props: DockState) {
  const { t } = useI18n();
  const {
    snapshots,
    batchByProject,
    nowMs,
    branches,
    onOpenImport,
    onOpenBundleImport,
    onOpenNewProject,
    onOpenEditProject,
    onOpenNewService,
    onSelectService,
    filteredGroups,
    handleStartProject,
    handleStopProject,
    treeQuery,
    setTreeQuery,
    collapsed,
    setCollapsed,
  } = props;
  /** Arrow keys move through the visible services; from the search field, down enters the list. */
  function onKeyDown(e: React.KeyboardEvent<HTMLElement>) {
    if (e.ctrlKey || e.metaKey || e.altKey || e.shiftKey || e.nativeEvent.isComposing) return;
    const target = e.target as HTMLElement;
    const rows = [...e.currentTarget.querySelectorAll<HTMLElement>('[data-row-focus]')];
    const at = rows.indexOf(target);
    let next: HTMLElement | undefined;
    if (at < 0) {
      if (e.key === 'ArrowDown' && target.tagName === 'INPUT') next = rows[0];
    } else if (e.key === 'ArrowDown') next = rows[at + 1];
    else if (e.key === 'ArrowUp') next = rows[at - 1];
    else if (e.key === 'Home') next = rows[0];
    else if (e.key === 'End') next = rows[rows.length - 1];
    if (!next) return;
    e.preventDefault();
    next.focus();
    onSelectService(next.dataset.rowFocus!);
  }

  return (
    <>
      <aside id="service-tree" className="service-tree" onKeyDown={onKeyDown}>
        {/* Clean Search + Add Toolbar */}
        <div className="flex shrink-0 items-center gap-2 p-3 pb-2">
          <div className="relative flex min-w-0 flex-1 items-center">
            <Search className="pointer-events-none absolute left-2.5 h-3.5 w-3.5 text-[var(--ds-fg-3)]" />
            <input
              value={treeQuery}
              onChange={(e) => setTreeQuery(e.target.value)}
              placeholder={t('tree.searchPlaceholder')}
              aria-label={t('tree.searchAria')}
              className="h-8 w-full rounded-md bg-[var(--ds-surface)] pl-8 pr-7 text-xs text-[var(--ds-fg)] placeholder:text-[var(--ds-fg-3)] ring-1 ring-inset ring-[var(--ds-hairline)] transition-[box-shadow] duration-150 focus:ring-2 focus:ring-[var(--ds-accent)]/40 focus:outline-none"
            />
            {treeQuery && (
              <button
                type="button"
                onClick={() => setTreeQuery('')}
                aria-label={t('common.clearSearch')}
                className="absolute right-2 rounded-full p-0.5 text-[var(--ds-fg-3)] hover:text-[var(--ds-fg)] cursor-pointer"
              >
                <X className="h-3 w-3" />
              </button>
            )}
          </div>
          <button
            type="button"
            onClick={onOpenBundleImport}
            title={t('tree.importBundleTitle')}
            aria-label={t('tree.importBundleAria')}
            className="flex h-8 w-8 shrink-0 items-center justify-center rounded-md bg-[var(--ds-surface)] text-[var(--ds-fg-2)] ring-1 ring-inset ring-[var(--ds-hairline)] [@media(hover:hover)]:hover:bg-[var(--ds-surface-raised)] [@media(hover:hover)]:hover:text-[var(--ds-fg)] active:scale-95 transition-[transform,background-color,color] duration-150 cursor-pointer"
          >
            <FileUp className="h-3.5 w-3.5" />
          </button>
          <button
            type="button"
            onClick={onOpenNewProject}
            title={t('tree.newProject')}
            aria-label={t('tree.newProject')}
            className="flex h-8 w-8 shrink-0 items-center justify-center rounded-md bg-[var(--ds-surface)] text-[var(--ds-fg-2)] ring-1 ring-inset ring-[var(--ds-hairline)] [@media(hover:hover)]:hover:bg-[var(--ds-surface-raised)] [@media(hover:hover)]:hover:text-[var(--ds-fg)] active:scale-95 transition-[transform,background-color,color] duration-150 cursor-pointer"
          >
            <Plus className="h-4 w-4" />
          </button>
        </div>

        {/* Project Groups & Service Items */}
        <div className="flex-1 overflow-y-auto px-2.5 pb-3 space-y-3">
          {!filteredGroups.length && (
            <p className="px-2 py-5 text-center text-xs text-[var(--ds-fg-3)]">
              {t('tree.noMatch')}
            </p>
          )}
          {filteredGroups.map(({ project, services: projServices, all }) => {
            const isCollapsed = Boolean(collapsed[project.id]);
            // Counted over the whole project, which is what the group buttons act on.
            const runningCount = all.filter((s) => isUp(snapshots[s.id])).length;
            const batch = batchByProject.get(project.id);
            const launch = launchCount(all, snapshots, batch, nowMs);
            const canStart = all.length > runningCount;
            const startLabel = t(runningCount ? 'tree.startRest' : 'tree.startGroup', {
              count: all.length - runningCount,
            });
            const projectBranch = sharedBranch(
              projServices.map((s) => s.id),
              branches,
            );

            return (
              <div key={project.id} className="select-none space-y-1">
                {/* Uncluttered Project Group Header */}
                <div className="group flex h-7 items-center justify-between gap-1 rounded-sm px-1.5">
                  <button
                    type="button"
                    onClick={() =>
                      setCollapsed((prev) => ({
                        ...prev,
                        [project.id]: !prev[project.id],
                      }))
                    }
                    title={project.name}
                    aria-expanded={!isCollapsed}
                    className="flex min-w-0 flex-1 items-center gap-1 text-left cursor-pointer"
                  >
                    {isCollapsed ? (
                      <ChevronRight className="h-3.5 w-3.5 shrink-0 text-[var(--ds-fg-3)]" />
                    ) : (
                      <ChevronDown className="h-3.5 w-3.5 shrink-0 text-[var(--ds-fg-3)]" />
                    )}
                    <span className="truncate text-xs font-semibold text-[var(--ds-fg-2)]">
                      {project.name}
                    </span>
                    {project.wait_for_port_ready && (
                      <span
                        title={t('tree.orderedTitle')}
                        className="tree-order shrink-0 text-[var(--ds-fg-3)]"
                      >
                        <ListOrdered className="h-3 w-3" />
                      </span>
                    )}
                    {launch ? (
                      <span
                        title={batch?.waiting ?? undefined}
                        className="shrink-0 tabular-nums text-2xs font-medium text-[var(--ds-warn-text)]"
                      >
                        {t('tree.readyCount', launch)}
                      </span>
                    ) : (
                      <span className="shrink-0 tabular-nums font-mono-code text-2xs text-[var(--ds-fg-3)]">
                        {runningCount}/{all.length}
                      </span>
                    )}
                    {projectBranch && (
                      <BranchLabel
                        branch={{ name: projectBranch, current: null }}
                        className="flex-1"
                      />
                    )}
                  </button>

                  <div className="flex shrink-0 items-center gap-0.5">
                    {canStart && (
                      <button
                        type="button"
                        onClick={() => handleStartProject(project)}
                        title={startLabel}
                        aria-label={startLabel}
                        className="flex h-6 w-6 items-center justify-center rounded-sm text-[var(--ds-ok-text)] opacity-75 transition-[opacity,background-color] group-hover:opacity-100 [@media(hover:hover)]:hover:bg-[var(--ds-ok-soft)] cursor-pointer"
                      >
                        <Play className="h-3 w-3 fill-current" />
                      </button>
                    )}
                    {runningCount > 0 && (
                      <button
                        type="button"
                        onClick={() => handleStopProject(project)}
                        title={t('tree.stopGroup')}
                        aria-label={t('tree.stopGroup')}
                        className="flex h-6 w-6 items-center justify-center rounded-sm text-[var(--ds-fg-2)] opacity-75 transition-[opacity,background-color,color] group-hover:opacity-100 [@media(hover:hover)]:hover:bg-[var(--ds-danger-soft)] [@media(hover:hover)]:hover:text-[var(--ds-danger-text)] cursor-pointer"
                      >
                        <Square className="h-2.5 w-2.5 fill-current" />
                      </button>
                    )}
                    <div className="hidden items-center gap-0.5 group-hover:flex group-focus-within:flex">
                      <button
                        type="button"
                        onClick={() => onOpenImport(project.id)}
                        title={t('tree.rescanProjectTitle')}
                        aria-label={t('tree.rescanProjectAria')}
                        className="flex h-6 w-6 items-center justify-center rounded-sm text-[var(--ds-fg-3)] [@media(hover:hover)]:hover:bg-[var(--ds-hover)] [@media(hover:hover)]:hover:text-[var(--ds-fg)] cursor-pointer"
                      >
                        <RefreshCw className="h-3 w-3" />
                      </button>
                      <button
                        type="button"
                        onClick={() => onOpenNewService(project.id)}
                        title={t('tree.addServiceTitle')}
                        aria-label={t('tree.addServiceAria')}
                        className="flex h-6 w-6 items-center justify-center rounded-sm text-[var(--ds-fg-3)] [@media(hover:hover)]:hover:bg-[var(--ds-hover)] [@media(hover:hover)]:hover:text-[var(--ds-fg)] cursor-pointer"
                      >
                        <Plus className="h-3.5 w-3.5" />
                      </button>
                      <button
                        type="button"
                        onClick={() => onOpenEditProject(project)}
                        title={t('tree.editProjectTitle')}
                        aria-label={t('tree.editProjectAria')}
                        className="flex h-6 w-6 items-center justify-center rounded-sm text-[var(--ds-fg-3)] [@media(hover:hover)]:hover:bg-[var(--ds-hover)] [@media(hover:hover)]:hover:text-[var(--ds-fg)] cursor-pointer"
                      >
                        <Settings2 className="h-3.5 w-3.5" />
                      </button>
                    </div>
                  </div>
                </div>

                {/* Service Items */}
                {!isCollapsed && (
                  <div className="space-y-1">
                    {projServices.length === 0 ? (
                      <button
                        type="button"
                        onClick={() => onOpenImport(project.id)}
                        className="w-full rounded-md border border-dashed border-[var(--ds-hairline-strong)] px-3 py-2 text-left text-xs text-[var(--ds-fg-3)] [@media(hover:hover)]:hover:bg-[var(--ds-hover)] [@media(hover:hover)]:hover:text-[var(--ds-fg-2)] cursor-pointer"
                      >
                        {t('tree.emptyProjectBtn')}
                      </button>
                    ) : (
                      projServices.map((svc) => (
                        <ServiceRow
                          key={svc.id}
                          {...props}
                          svc={svc}
                          project={project}
                          projectBranch={projectBranch}
                        />
                      ))
                    )}
                  </div>
                )}
              </div>
            );
          })}
        </div>
      </aside>
    </>
  );
}

import React from 'react';
import {
  AlertTriangle,
  CheckCircle2,
  ChevronDown,
  ChevronRight,
  Circle,
  FolderOpen,
  FolderSearch,
  RefreshCw,
} from 'lucide-react';
import {
  api,
  isTauriRuntime,
  pickDirectory,
  type Project,
  type ProjectRescanResult,
  type ScanResult,
  type ServiceCreateIn,
  type ServiceKind,
  type ServiceUpdateIn,
  type Toolchain,
} from '../api';
import {
  Button,
  FieldLabel,
  inputClass,
  SegmentedControl,
  SelectField,
  ServiceIconBadge,
  SlideDrawer,
  Tag,
} from './UiPrimitives';
import { RescanDiffView } from './RescanDiffView';
import { useI18n } from '../i18n';
import { IS_MAC } from '../utils/platform';

function kindLabel(kind: ServiceKind): string {
  switch (kind) {
    case 'node':
      return 'Node.js';
    case 'java_maven':
      return 'Maven';
    case 'java_gradle':
      return 'Gradle';
    case 'java_jar':
      return 'JAR';
    case 'python':
      return 'Python';
    case 'go':
      return 'Go';
    default:
      return 'Custom';
  }
}

export function ImportDirectoryDrawer({
  open,
  projects,
  jdks,
  initialProjectId,
  onClose,
  onImported,
  onToast,
}: {
  open: boolean;
  projects: Project[];
  jdks: Toolchain[];
  initialProjectId?: string | null;
  onClose: () => void;
  onImported: (firstServiceId?: string) => void;
  onToast: (msg: string, tone?: 'ok' | 'error') => void;
}) {
  const { t } = useI18n();
  const [dirPath, setDirPath] = React.useState('');
  const [scanning, setScanning] = React.useState(false);
  const [importing, setImporting] = React.useState(false);

  // Fresh import state
  const [scanResult, setScanResult] = React.useState<ScanResult | null>(null);
  const [selectedIdx, setSelectedIdx] = React.useState<Set<number>>(new Set());
  const [showOtherModules, setShowOtherModules] = React.useState(false);

  // Incremental rescan state (when targetMode === 'existing')
  const [rescanResult, setRescanResult] = React.useState<ProjectRescanResult | null>(null);
  const [selectedAddedIdx, setSelectedAddedIdx] = React.useState<Set<number>>(new Set());
  const [selectedChangedIds, setSelectedChangedIds] = React.useState<Set<string>>(new Set());
  const [selectedMissingIds, setSelectedMissingIds] = React.useState<Set<string>>(new Set());

  const [targetMode, setTargetMode] = React.useState<'new' | 'existing'>('new');
  const [projectName, setProjectName] = React.useState('');
  const [existingProjectId, setExistingProjectId] = React.useState('');
  const [defaultJdkId, setDefaultJdkId] = React.useState('');

  const runFreshScan = React.useCallback(
    async (pathToScan: string) => {
      const clean = pathToScan.trim();
      if (!clean) {
        onToast(t('import.pathRequired'), 'error');
        return;
      }
      setScanning(true);
      try {
        const res = await api.scanDirectory(clean);
        setScanResult(res);
        setRescanResult(null);
        setShowOtherModules(false);
        setProjectName((prev) => prev.trim() || res.suggested_project_name);
        const initial = new Set<number>();
        res.candidates.forEach((c, idx) => {
          if (c.recommended) initial.add(idx);
        });
        if (initial.size === 0 && res.candidates.length > 0) {
          res.candidates.forEach((_, idx) => initial.add(idx));
        }
        setSelectedIdx(initial);
      } catch (err) {
        onToast(err instanceof Error ? err.message : t('import.scanFailed'), 'error');
      } finally {
        setScanning(false);
      }
    },
    [onToast, t],
  );

  const runRescan = React.useCallback(
    async (projectId: string, overrideDir?: string) => {
      if (!projectId) {
        onToast(t('import.selectProjectRequired'), 'error');
        return;
      }
      setScanning(true);
      try {
        const res = await api.rescanProject(projectId, overrideDir?.trim() || null);
        setRescanResult(res);
        setScanResult(null);
        setDirPath(res.scan_dir);
        const initialAdded = new Set<number>();
        res.added.forEach((c, idx) => {
          if (c.recommended) initialAdded.add(idx);
        });
        if (initialAdded.size === 0 && res.added.length > 0) {
          res.added.forEach((_, idx) => initialAdded.add(idx));
        }
        setSelectedAddedIdx(initialAdded);
        setSelectedChangedIds(new Set());
        setSelectedMissingIds(new Set());
      } catch (err) {
        onToast(err instanceof Error ? err.message : t('import.scanFailed'), 'error');
      } finally {
        setScanning(false);
      }
    },
    [onToast, t],
  );

  const projectsRef = React.useRef(projects);
  projectsRef.current = projects;
  const runRescanRef = React.useRef(runRescan);
  runRescanRef.current = runRescan;

  React.useEffect(() => {
    if (!open) return;
    const currentProjects = projectsRef.current;
    setScanResult(null);
    setRescanResult(null);
    setSelectedIdx(new Set());
    setSelectedAddedIdx(new Set());
    setSelectedChangedIds(new Set());
    setSelectedMissingIds(new Set());
    setProjectName('');
    setDefaultJdkId('');

    if (initialProjectId && currentProjects.some((p) => p.id === initialProjectId)) {
      const proj = currentProjects.find((p) => p.id === initialProjectId);
      setTargetMode('existing');
      setExistingProjectId(initialProjectId);
      const root = proj?.root_dir ?? '';
      setDirPath(root);
      if (root.trim()) {
        void runRescanRef.current(initialProjectId, root);
      }
    } else {
      setTargetMode('new');
      setExistingProjectId(currentProjects[0]?.id ?? '');
      setDirPath('');
    }
  }, [open, initialProjectId]);

  const runActiveScan = React.useCallback(
    async (pathToScan: string, mode = targetMode, projId = existingProjectId) => {
      if (mode === 'existing' && projId) {
        await runRescan(projId, pathToScan);
      } else {
        await runFreshScan(pathToScan);
      }
    },
    [existingProjectId, runFreshScan, runRescan, targetMode],
  );

  async function handleBrowseDir() {
    if (!isTauriRuntime()) {
      const demoPath = 'E:\\work\\mall-stack';
      setDirPath(demoPath);
      await runActiveScan(demoPath);
      return;
    }
    const picked = await pickDirectory(t('import.pickRootTitle'));
    if (picked) {
      setDirPath(picked);
      await runActiveScan(picked);
    }
  }

  function handleModeChange(next: 'new' | 'existing') {
    if (next === 'existing' && projects.length === 0) return;
    setTargetMode(next);
    if (next === 'existing') {
      const pid = existingProjectId || projects[0]?.id || '';
      setExistingProjectId(pid);
      const proj = projects.find((p) => p.id === pid);
      const targetDir = dirPath.trim() || proj?.root_dir || '';
      if (pid && targetDir) {
        setDirPath(targetDir);
        void runRescan(pid, targetDir);
      }
    } else if (dirPath.trim()) {
      void runFreshScan(dirPath);
    }
  }

  function handleExistingProjectChange(nextProjectId: string) {
    setExistingProjectId(nextProjectId);
    const proj = projects.find((p) => p.id === nextProjectId);
    const nextDir = proj?.root_dir.trim() || dirPath.trim();
    if (nextDir) {
      setDirPath(nextDir);
      void runRescan(nextProjectId, nextDir);
    }
  }

  function toggleCandidate(idx: number) {
    setSelectedIdx((prev) => {
      const next = new Set(prev);
      if (next.has(idx)) next.delete(idx);
      else next.add(idx);
      return next;
    });
  }

  function toggleAdded(idx: number) {
    setSelectedAddedIdx((prev) => {
      const next = new Set(prev);
      if (next.has(idx)) next.delete(idx);
      else next.add(idx);
      return next;
    });
  }

  function toggleChanged(serviceId: string) {
    setSelectedChangedIds((prev) => {
      const next = new Set(prev);
      if (next.has(serviceId)) next.delete(serviceId);
      else next.add(serviceId);
      return next;
    });
  }

  function toggleMissing(serviceId: string) {
    setSelectedMissingIds((prev) => {
      const next = new Set(prev);
      if (next.has(serviceId)) next.delete(serviceId);
      else next.add(serviceId);
      return next;
    });
  }

  async function handleImportNew() {
    if (!scanResult || selectedIdx.size === 0) return;

    const name = projectName.trim() || scanResult.suggested_project_name;
    if (!name) {
      onToast(t('import.projectNameRequired'), 'error');
      return;
    }
    setImporting(true);
    let targetProjectId: string;
    try {
      const createdProj = await api.createProject({
        name,
        root_dir: scanResult.root_dir,
        default_jdk_id: defaultJdkId || null,
      });
      targetProjectId = createdProj.id;
    } catch (err) {
      setImporting(false);
      onToast(err instanceof Error ? err.message : t('import.createProjectFailed'), 'error');
      return;
    }

    try {
      const chosen = scanResult.candidates.filter((_, idx) => selectedIdx.has(idx));
      const inputs: ServiceCreateIn[] = chosen.map((c, idx) => ({
        project_id: targetProjectId,
        name: c.name,
        kind: c.kind,
        root_dir: c.root_dir,
        working_dir: c.working_dir,
        module_name: c.module_name,
        command: c.command,
        pre_command: c.pre_command,
        expected_port: c.expected_port,
        runtime_id: c.runtime_id,
        auto_start_order: c.kind.startsWith('java_') ? idx : idx + 10,
        sort_order: idx,
      }));
      const created = await api.batchCreateServices(inputs);
      onToast(t('import.importedCount', { count: created.length }));
      onClose();
      onImported(created[0]?.id);
    } catch (err) {
      onToast(err instanceof Error ? err.message : t('import.importFailed'), 'error');
    } finally {
      setImporting(false);
    }
  }

  async function handleApplyRescan() {
    if (!rescanResult) return;
    const addedList = rescanResult.added.filter((_, idx) => selectedAddedIdx.has(idx));
    const changedList = rescanResult.changed.filter((item) =>
      selectedChangedIds.has(item.service_id),
    );
    const missingList = rescanResult.missing.filter(
      (item) => !item.is_running && selectedMissingIds.has(item.service_id),
    );
    if (addedList.length + changedList.length + missingList.length === 0) return;

    setImporting(true);
    try {
      let firstCreatedId: string | undefined;
      if (addedList.length > 0) {
        const baseSort =
          rescanResult.unchanged.length + rescanResult.changed.length + rescanResult.missing.length;
        const inputs: ServiceCreateIn[] = addedList.map((c, idx) => ({
          project_id: rescanResult.project_id,
          name: c.name,
          kind: c.kind,
          root_dir: c.root_dir,
          working_dir: c.working_dir,
          module_name: c.module_name,
          command: c.command,
          pre_command: c.pre_command,
          expected_port: c.expected_port,
          runtime_id: c.runtime_id,
          auto_start_order: c.kind.startsWith('java_') ? idx : idx + 10,
          sort_order: baseSort + idx,
        }));
        const created = await api.batchCreateServices(inputs);
        firstCreatedId = created[0]?.id;
      }

      for (const item of changedList) {
        const patch: ServiceUpdateIn = {};
        for (const diff of item.diffs) {
          if (diff.field === 'command') patch.command = item.candidate.command;
          else if (diff.field === 'pre_command') patch.pre_command = item.candidate.pre_command;
          else if (diff.field === 'expected_port')
            patch.expected_port = item.candidate.expected_port;
        }
        await api.updateService(item.service_id, patch);
      }

      for (const item of missingList) {
        await api.deleteService(item.service_id);
      }

      onToast(
        t('import.rescanAppliedToast', {
          added: addedList.length,
          updated: changedList.length,
          removed: missingList.length,
        }),
      );
      onClose();
      onImported(firstCreatedId);
    } catch (err) {
      onToast(err instanceof Error ? err.message : t('import.importFailed'), 'error');
    } finally {
      setImporting(false);
    }
  }

  const totalRescanOps =
    selectedAddedIdx.size + selectedChangedIds.size + selectedMissingIds.size;
  const hasResult = targetMode === 'existing' ? Boolean(rescanResult) : Boolean(scanResult);
  const isRescanDrawer = Boolean(initialProjectId) || targetMode === 'existing';

  return (
    <SlideDrawer
      open={open}
      title={isRescanDrawer ? t('import.rescanTitle') : t('import.drawerTitle')}
      subtitle={isRescanDrawer ? t('import.rescanSubtitle') : t('import.drawerSubtitle')}
      widthClass="max-w-[580px]"
      onClose={onClose}
    >
      <div className="space-y-5">
        <FieldLabel label={t('import.dirLabel')} hint={t('import.dirHint')}>
          <div className="flex gap-2">
            <input
              value={dirPath}
              onChange={(e) => setDirPath(e.target.value)}
              onKeyDown={(e) => {
                if (e.key === 'Enter') {
                  e.preventDefault();
                  void runActiveScan(dirPath);
                }
              }}
              placeholder={t('import.dirPlaceholder', {
                path: IS_MAC ? '~/Projects/mall-platform' : 'E:\\Project\\mall-platform',
              })}
              className={`${inputClass} font-mono-code`}
            />
            <Button type="button" size="md" variant="secondary" onClick={handleBrowseDir}>
              <FolderOpen className="h-3.5 w-3.5" />
              {t('common.browse')}
            </Button>
            <Button
              type="button"
              size="md"
              variant="accent"
              disabled={scanning || (!dirPath.trim() && targetMode === 'new')}
              onClick={() => void runActiveScan(dirPath)}
            >
              {scanning ? (
                <RefreshCw className="h-3.5 w-3.5 animate-spin" />
              ) : (
                <FolderSearch className="h-3.5 w-3.5" />
              )}
              {t('common.scan')}
            </Button>
          </div>
        </FieldLabel>

        {!hasResult && !scanning && (
          <button
            type="button"
            onClick={handleBrowseDir}
            className="flex w-full flex-col items-center justify-center rounded-xl border border-dashed border-[var(--ds-hairline-strong)] bg-[var(--ds-surface)]/35 px-6 py-10 text-center [@media(hover:hover)]:hover:bg-[var(--ds-surface)]/65 transition-colors cursor-pointer"
          >
            <span className="flex h-11 w-11 items-center justify-center rounded-xl bg-[var(--ds-accent-soft)] text-[var(--ds-accent-text)]">
              <FolderOpen className="h-5 w-5" />
            </span>
            <p className="mt-3 text-sm font-semibold text-[var(--ds-fg)]">
              {t('import.dropTitle')}
            </p>
            <p className="mt-1 text-xs text-[var(--ds-fg-3)]">{t('import.dropDesc')}</p>
          </button>
        )}

        {hasResult && (
          <>
            <div className="rounded-xl bg-[var(--ds-surface)]/55 p-4 ring-1 ring-inset ring-[var(--ds-hairline)] space-y-3.5">
              <div className="flex items-center justify-between gap-2">
                <span className="text-sm font-semibold text-[var(--ds-fg)]">
                  {t('import.targetGroup')}
                </span>
                <SegmentedControl
                  size="xs"
                  value={targetMode}
                  onChange={handleModeChange}
                  options={[
                    { value: 'new', label: t('import.modeNew') },
                    { value: 'existing', label: t('import.modeExisting') },
                  ]}
                />
              </div>

              {targetMode === 'new' ? (
                <div className="grid grid-cols-1 gap-3 sm:grid-cols-2">
                  <FieldLabel label={t('import.projectNameLabel')}>
                    <input
                      value={projectName}
                      onChange={(e) => setProjectName(e.target.value)}
                      placeholder={t('import.projectNamePlaceholder')}
                      className={inputClass}
                    />
                  </FieldLabel>
                  <FieldLabel label={t('import.defaultJdkLabel')} hint={t('common.optional')}>
                    <SelectField
                      value={defaultJdkId}
                      onChange={(e) => setDefaultJdkId(e.target.value)}
                    >
                      <option value="">{t('import.inheritGlobalJdk')}</option>
                      {jdks.map((jdk) => (
                        <option key={jdk.id} value={jdk.id}>
                          {jdk.name} {jdk.version ? `(${jdk.version})` : ''}
                        </option>
                      ))}
                    </SelectField>
                  </FieldLabel>
                </div>
              ) : (
                <FieldLabel label={t('import.selectExistingProject')}>
                  <SelectField
                    value={existingProjectId}
                    onChange={(e) => handleExistingProjectChange(e.target.value)}
                  >
                    {projects.map((p) => (
                      <option key={p.id} value={p.id}>
                        {p.name}
                      </option>
                    ))}
                  </SelectField>
                </FieldLabel>
              )}
            </div>

            {targetMode === 'existing' && rescanResult ? (
              <RescanDiffView
                result={rescanResult}
                selectedAddedIdx={selectedAddedIdx}
                selectedChangedIds={selectedChangedIds}
                selectedMissingIds={selectedMissingIds}
                onToggleAdded={toggleAdded}
                onSelectAddedBatch={setSelectedAddedIdx}
                onToggleChanged={toggleChanged}
                onToggleMissing={toggleMissing}
              />
            ) : (
              scanResult && (
                <>
                  {scanResult.warnings.length > 0 && (
                    <div className="rounded-lg bg-[var(--ds-warn-soft)] px-4 py-3 text-xs text-[var(--ds-warn-text)] space-y-1">
                      {scanResult.warnings.map((w, idx) => (
                        <div key={idx} className="flex items-start gap-2">
                          <AlertTriangle className="mt-0.5 h-3.5 w-3.5 shrink-0" />
                          <span>{w}</span>
                        </div>
                      ))}
                    </div>
                  )}

                  <div className="space-y-2.5">
                    <div className="flex items-center justify-between">
                      <span className="text-sm font-semibold text-[var(--ds-fg)]">
                        {t('import.detectedServices', { count: scanResult.candidates.length })}
                      </span>
                      {scanResult.candidates.length > 0 && (
                        <div className="flex items-center gap-1">
                          <Button
                            size="xs"
                            variant="ghost"
                            onClick={() =>
                              setSelectedIdx(new Set(scanResult.candidates.map((_, i) => i)))
                            }
                          >
                            {t('import.selectAll')}
                          </Button>
                          <Button
                            size="xs"
                            variant="ghost"
                            onClick={() =>
                              setSelectedIdx(
                                new Set(
                                  scanResult.candidates
                                    .map((c, i) => (c.recommended ? i : -1))
                                    .filter((i) => i >= 0),
                                ),
                              )
                            }
                          >
                            {t('import.onlyRecommended')}
                          </Button>
                          <Button
                            size="xs"
                            variant="ghost"
                            onClick={() => setSelectedIdx(new Set())}
                          >
                            {t('common.clear')}
                          </Button>
                        </div>
                      )}
                    </div>

                    {scanResult.candidates.length === 0 ? (
                      <div className="rounded-lg bg-[var(--ds-surface)]/45 p-5 text-sm text-[var(--ds-fg-3)]">
                        {t('import.noneFound')}
                      </div>
                    ) : (
                      (() => {
                        const indexed = scanResult.candidates.map((cand, idx) => ({ cand, idx }));
                        const runnable = indexed.filter((x) => x.cand.recommended);
                        const others = indexed.filter((x) => !x.cand.recommended);

                        const renderRow = ({
                          cand,
                          idx,
                        }: {
                          cand: (typeof scanResult.candidates)[number];
                          idx: number;
                        }) => {
                          const checked = selectedIdx.has(idx);
                          return (
                            <div
                              key={`${cand.kind}-${cand.name}-${idx}`}
                              onClick={() => toggleCandidate(idx)}
                              className={`flex items-start gap-3 rounded-lg p-3.5 cursor-pointer transition-[background-color,box-shadow] duration-150 ${
                                checked
                                  ? 'bg-[var(--ds-surface-raised)] ring-1 ring-inset ring-[var(--ds-accent)]/45'
                                  : 'bg-[var(--ds-surface)]/40 ring-1 ring-inset ring-[var(--ds-hairline)] [@media(hover:hover)]:hover:bg-[var(--ds-surface)]/75'
                              }`}
                            >
                              <span className="mt-1 shrink-0">
                                {checked ? (
                                  <CheckCircle2 className="h-4 w-4 text-[var(--ds-accent)]" />
                                ) : (
                                  <Circle className="h-4 w-4 text-[var(--ds-fg-3)]" />
                                )}
                              </span>
                              <ServiceIconBadge kind={cand.kind} size="sm" />
                              <div className="min-w-0 flex-1 space-y-1">
                                <div className="flex flex-wrap items-center gap-2">
                                  <span className="text-sm font-semibold text-[var(--ds-fg)]">
                                    {cand.name}
                                  </span>
                                  <Tag
                                    tone={
                                      cand.kind === 'node'
                                        ? 'ok'
                                        : cand.kind === 'python' ||
                                            cand.kind === 'go' ||
                                            cand.kind === 'java_jar'
                                          ? 'accent'
                                          : 'warn'
                                    }
                                  >
                                    {kindLabel(cand.kind)}
                                  </Tag>
                                  {cand.expected_port && (
                                    <span className="font-mono-code text-2xs text-[var(--ds-fg-2)]">
                                      :{cand.expected_port}
                                    </span>
                                  )}
                                </div>
                                <div className="text-xs text-[var(--ds-fg-3)]">
                                  {cand.description}
                                </div>
                                <div className="truncate rounded-sm bg-[var(--ds-canvas)] px-2.5 py-1 font-mono-code text-2xs text-[var(--ds-fg-2)]">
                                  {cand.command}
                                </div>
                              </div>
                            </div>
                          );
                        };

                        return (
                          <div className="space-y-3">
                            {runnable.length > 0 && (
                              <div className="space-y-2">{runnable.map(renderRow)}</div>
                            )}

                            {others.length > 0 && (
                              <div className="space-y-2 pt-1">
                                <button
                                  type="button"
                                  onClick={() => setShowOtherModules((v) => !v)}
                                  className="flex w-full items-center justify-between rounded-md bg-[var(--ds-surface)]/45 px-3.5 py-2 text-xs text-[var(--ds-fg-2)] ring-1 ring-inset ring-[var(--ds-hairline)] [@media(hover:hover)]:hover:bg-[var(--ds-surface)] cursor-pointer"
                                >
                                  <span className="flex items-center gap-1.5">
                                    {showOtherModules ? (
                                      <ChevronDown className="h-3.5 w-3.5" />
                                    ) : (
                                      <ChevronRight className="h-3.5 w-3.5" />
                                    )}
                                    <span>
                                      {t('import.otherModules', { count: others.length })}
                                    </span>
                                  </span>
                                  <span className="text-2xs text-[var(--ds-fg-3)]">
                                    {showOtherModules
                                      ? t('import.collapse')
                                      : t('import.expand')}
                                  </span>
                                </button>

                                {showOtherModules && (
                                  <div className="space-y-2">{others.map(renderRow)}</div>
                                )}
                              </div>
                            )}
                          </div>
                        );
                      })()
                    )}
                  </div>
                </>
              )
            )}
          </>
        )}

        <div className="flex justify-end gap-2 border-t border-[var(--ds-hairline)] pt-4">
          <Button type="button" variant="secondary" onClick={onClose}>
            {t('common.cancel')}
          </Button>
          {targetMode === 'existing' ? (
            <Button
              type="button"
              variant="accent"
              disabled={!rescanResult || totalRescanOps === 0 || importing}
              onClick={() => void handleApplyRescan()}
            >
              {importing
                ? t('import.rescanApplying')
                : t('import.rescanApplyBtn', { count: totalRescanOps })}
            </Button>
          ) : (
            <Button
              type="button"
              variant="accent"
              disabled={!scanResult || selectedIdx.size === 0 || importing}
              onClick={() => void handleImportNew()}
            >
              {importing
                ? t('import.importing')
                : t('import.submitBtn', { count: selectedIdx.size })}
            </Button>
          )}
        </div>
      </div>
    </SlideDrawer>
  );
}

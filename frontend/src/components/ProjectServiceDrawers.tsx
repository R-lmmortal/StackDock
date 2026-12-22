import React from 'react';
import { ArrowDown, ArrowUp, Download, FolderOpen, ListOrdered } from 'lucide-react';
import {
  api,
  isTauriRuntime,
  pickDirectory,
  pickSaveBundlePath,
  type BundleExportReport,
  type Project,
  type Service,
  type ServiceKind,
  type Toolchain,
} from '../api';
import {
  AppleSwitch,
  Button,
  ConfirmDeleteButton,
  FieldLabel,
  inputClass,
  SelectField,
  SlideDrawer,
} from './UiPrimitives';
import { useI18n } from '../i18n';
import { IS_MAC } from '../utils/platform';
import { runtimeKind } from '../utils/runtimes';
import { ToolchainSelect } from './ToolchainSelect';

export function ProjectDrawer({
  open,
  editingProject,
  projectServices = [],
  toolchains,
  onClose,
  onSaved,
  onDeleted,
  onToast,
}: {
  open: boolean;
  editingProject: Project | null;
  projectServices?: Service[];
  toolchains: Toolchain[];
  onClose: () => void;
  onSaved: (project: Project) => void;
  onDeleted?: (projectId: string) => void;
  onToast: (msg: string, tone?: 'ok' | 'error') => void;
}) {
  const { t } = useI18n();
  const [name, setName] = React.useState('');
  const [rootDir, setRootDir] = React.useState('');
  const [defaultJdkId, setDefaultJdkId] = React.useState('');
  const [defaultMavenId, setDefaultMavenId] = React.useState('');
  const [defaultGradleId, setDefaultGradleId] = React.useState('');
  const [defaultNodeId, setDefaultNodeId] = React.useState('');
  const [defaultPythonId, setDefaultPythonId] = React.useState('');
  const [defaultGoId, setDefaultGoId] = React.useState('');
  const [waitForPortReady, setWaitForPortReady] = React.useState(false);
  const [orderMap, setOrderMap] = React.useState<Record<string, number>>({});
  const [notes, setNotes] = React.useState('');
  const [nameError, setNameError] = React.useState('');
  const [saving, setSaving] = React.useState(false);
  const [redactSensitive, setRedactSensitive] = React.useState(true);
  const [exporting, setExporting] = React.useState(false);
  const [exportReport, setExportReport] = React.useState<BundleExportReport | null>(null);

  const jdks = React.useMemo(() => toolchains.filter((t) => t.kind === 'jdk'), [toolchains]);
  const mavens = React.useMemo(() => toolchains.filter((t) => t.kind === 'maven'), [toolchains]);
  const gradles = React.useMemo(() => toolchains.filter((t) => t.kind === 'gradle'), [toolchains]);

  const editingProjectId = editingProject?.id ?? null;
  const editingProjectRef = React.useRef(editingProject);
  editingProjectRef.current = editingProject;
  const projectServicesRef = React.useRef(projectServices);
  projectServicesRef.current = projectServices;

  React.useEffect(() => {
    if (!open) return;
    const currentProj = editingProjectRef.current;
    const currentServices = projectServicesRef.current;
    setNameError('');
    setExportReport(null);
    setRedactSensitive(true);
    if (currentProj) {
      setName(currentProj.name);
      setRootDir(currentProj.root_dir);
      setDefaultJdkId(currentProj.default_jdk_id ?? '');
      setDefaultMavenId(currentProj.default_maven_id ?? '');
      setDefaultGradleId(currentProj.default_gradle_id ?? '');
      setDefaultNodeId(currentProj.default_node_id ?? '');
      setDefaultPythonId(currentProj.default_python_id ?? '');
      setDefaultGoId(currentProj.default_go_id ?? '');
      setWaitForPortReady(currentProj.wait_for_port_ready);
      setNotes(currentProj.notes);
      const map: Record<string, number> = {};
      for (const s of currentServices) {
        map[s.id] = s.auto_start_order;
      }
      setOrderMap(map);
    } else {
      setName('');
      setRootDir('');
      setDefaultJdkId('');
      setDefaultMavenId('');
      setDefaultGradleId('');
      setDefaultNodeId('');
      setDefaultPythonId('');
      setDefaultGoId('');
      setWaitForPortReady(false);
      setOrderMap({});
      setNotes('');
    }
  }, [open, editingProjectId]);

  const orderedServices = React.useMemo(() => {
    return [...projectServices].sort((a, b) => {
      const oa = orderMap[a.id] ?? a.auto_start_order;
      const ob = orderMap[b.id] ?? b.auto_start_order;
      if (oa !== ob) return oa - ob;
      return a.sort_order - b.sort_order;
    });
  }, [projectServices, orderMap]);

  function bumpOrder(serviceId: string, delta: number) {
    setOrderMap((prev) => ({
      ...prev,
      [serviceId]: Math.max(0, (prev[serviceId] ?? 0) + delta),
    }));
  }

  async function handlePickRoot() {
    const dir = await pickDirectory(t('projectDrawer.pickRoot'));
    if (dir) {
      setRootDir(dir);
      if (!name.trim()) {
        const guessed = dir.split(/[\\/]/).filter(Boolean).pop();
        if (guessed) setName(guessed);
      }
    }
  }

  async function handleSubmit(e: React.FormEvent) {
    e.preventDefault();
    const cleanName = name.trim();
    if (!cleanName) {
      setNameError(t('projectDrawer.nameRequired'));
      return;
    }
    setSaving(true);
    try {
      const payload = {
        name: cleanName,
        root_dir: rootDir.trim(),
        default_jdk_id: defaultJdkId || null,
        default_maven_id: defaultMavenId || null,
        default_gradle_id: defaultGradleId || null,
        default_node_id: defaultNodeId || null,
        default_python_id: defaultPythonId || null,
        default_go_id: defaultGoId || null,
        wait_for_port_ready: waitForPortReady,
        notes,
      };
      const saved = editingProject
        ? await api.updateProject(editingProject.id, payload)
        : await api.createProject(payload);
      if (editingProject && projectServices.length > 0) {
        const orderUpdates = projectServices.map((s) => ({
          service_id: s.id,
          auto_start_order: orderMap[s.id] ?? s.auto_start_order,
        }));
        await api.updateServiceOrders(orderUpdates);
      }
      onToast(editingProject ? t('projectDrawer.updated') : t('projectDrawer.created'));
      onClose();
      onSaved(saved);
    } catch (err) {
      onToast(err instanceof Error ? err.message : t('projectDrawer.saveFailed'), 'error');
    } finally {
      setSaving(false);
    }
  }

  async function handleExportBundle() {
    if (!editingProject) return;
    const safeName =
      editingProject.name
        .trim()
        .replace(/[<>:"/\\|?*]+/g, '-')
        .replace(/\s+/g, '-') || 'project';
    const defaultFile = `${safeName}.stackdock.json`;
    const targetPath = isTauriRuntime() ? await pickSaveBundlePath(defaultFile) : defaultFile;
    if (!targetPath) return;
    setExporting(true);
    try {
      const report = await api.exportProjectBundle(editingProject.id, targetPath, redactSensitive);
      setExportReport(report);
      onToast(
        report.redacted_keys.length > 0
          ? t('projectDrawer.bundleExportedRedactedToast', {
              count: report.service_count,
              redacted: report.redacted_keys.length,
            })
          : t('projectDrawer.bundleExportedToast', { count: report.service_count }),
      );
    } catch (err) {
      onToast(
        err instanceof Error ? err.message : t('projectDrawer.bundleExportFailed'),
        'error',
      );
    } finally {
      setExporting(false);
    }
  }

  async function handleDelete() {
    if (!editingProject) return;
    try {
      await api.deleteProject(editingProject.id);
      onToast(t('projectDrawer.deleted', { name: editingProject.name }));
      onClose();
      onDeleted?.(editingProject.id);
    } catch (err) {
      onToast(err instanceof Error ? err.message : t('common.deleteFailed'), 'error');
    }
  }

  return (
    <SlideDrawer
      open={open}
      title={editingProject ? t('projectDrawer.editTitle') : t('projectDrawer.newTitle')}
      subtitle={t('projectDrawer.subtitle')}
      onClose={onClose}
    >
      <form noValidate onSubmit={handleSubmit} className="space-y-4">
        <FieldLabel label={t('projectDrawer.nameLabel')} hint={t('common.required')} error={nameError}>
          <input
            autoFocus
            value={name}
            onChange={(e) => {
              setName(e.target.value);
              if (nameError) setNameError('');
            }}
            placeholder={t('projectDrawer.namePlaceholder')}
            className={inputClass}
          />
        </FieldLabel>

        <FieldLabel label={t('projectDrawer.rootLabel')} hint={t('common.optional')}>
          <div className="flex gap-1.5">
            <input
              value={rootDir}
              onChange={(e) => setRootDir(e.target.value)}
              placeholder={t('projectDrawer.rootPlaceholder', {
                path: IS_MAC ? '~/Projects/mall' : 'E:\\Project\\mall',
              })}
              className={`${inputClass} font-mono-code`}
            />
            {isTauriRuntime() && (
              <Button type="button" size="md" variant="secondary" onClick={handlePickRoot}>
                <FolderOpen className="h-3.5 w-3.5" />
              </Button>
            )}
          </div>
        </FieldLabel>

        <FieldLabel label={t('projectDrawer.jdkLabel')} hint={t('projectDrawer.jdkHint')}>
          <SelectField
            value={defaultJdkId}
            onChange={(e) => setDefaultJdkId(e.target.value)}
          >
            <option value="">{t('import.inheritGlobalJdk')}</option>
            {jdks.map((tc) => (
              <option key={tc.id} value={tc.id}>
                {tc.name} {tc.version ? `(${tc.version})` : ''}
              </option>
            ))}
          </SelectField>
        </FieldLabel>

        <div className="grid grid-cols-2 gap-3">
          <FieldLabel label={t('projectDrawer.mavenLabel')}>
            <SelectField
              value={defaultMavenId}
              onChange={(e) => setDefaultMavenId(e.target.value)}
            >
              <option value="">{t('projectDrawer.inheritWrapper')}</option>
              {mavens.map((tc) => (
                <option key={tc.id} value={tc.id}>
                  {tc.name}
                </option>
              ))}
            </SelectField>
          </FieldLabel>

          <FieldLabel label={t('projectDrawer.gradleLabel')}>
            <SelectField
              value={defaultGradleId}
              onChange={(e) => setDefaultGradleId(e.target.value)}
            >
              <option value="">{t('projectDrawer.inheritWrapper')}</option>
              {gradles.map((tc) => (
                <option key={tc.id} value={tc.id}>
                  {tc.name}
                </option>
              ))}
            </SelectField>
          </FieldLabel>
        </div>

        <FieldLabel label={t('projectDrawer.runtimeLabel', { name: 'Python' })} hint={t('projectDrawer.pythonHint')}>
          <ToolchainSelect
            value={defaultPythonId}
            onChange={setDefaultPythonId}
            toolchains={toolchains.filter((tc) => tc.kind === 'python')}
            inherit={t('projectDrawer.inheritGlobal')}
          />
        </FieldLabel>

        <div className="grid grid-cols-2 gap-3">
          <FieldLabel label={t('projectDrawer.runtimeLabel', { name: 'Node.js' })}>
            <ToolchainSelect
              value={defaultNodeId}
              onChange={setDefaultNodeId}
              toolchains={toolchains.filter((tc) => tc.kind === 'node')}
              inherit={t('projectDrawer.inheritGlobal')}
            />
          </FieldLabel>

          <FieldLabel label={t('projectDrawer.runtimeLabel', { name: 'Go' })}>
            <ToolchainSelect
              value={defaultGoId}
              onChange={setDefaultGoId}
              toolchains={toolchains.filter((tc) => tc.kind === 'go')}
              inherit={t('projectDrawer.inheritGlobal')}
            />
          </FieldLabel>
        </div>

        {/* Ordered Startup & Port Readiness Orchestration */}
        <div className="rounded-xl bg-[var(--ds-surface)]/55 p-4 ring-1 ring-inset ring-[var(--ds-hairline)] space-y-3">
          <div className="flex items-start justify-between gap-3">
            <div>
              <div className="flex items-center gap-1.5 text-sm font-semibold text-[var(--ds-fg)]">
                <ListOrdered className="h-3.5 w-3.5 text-[var(--ds-fg-2)]" />
                <span>{t('projectDrawer.orderedTitle')}</span>
              </div>
              <p className="mt-1 text-xs leading-snug text-[var(--ds-fg-3)]">
                {t('projectDrawer.orderedDesc')}
              </p>
            </div>
            <AppleSwitch
              checked={waitForPortReady}
              onChange={setWaitForPortReady}
              label={t('projectDrawer.orderedTitle')}
            />
          </div>

          {editingProject && orderedServices.length > 0 && (
            <div className="space-y-1.5 border-t border-[var(--ds-hairline)] pt-2.5">
              <div className="flex items-center justify-between text-2xs text-[var(--ds-fg-3)]">
                <span>{t('projectDrawer.stageOrderTitle')}</span>
                <span>{t('projectDrawer.stageOrderExample')}</span>
              </div>
              <div className="divide-y divide-[var(--ds-hairline)] rounded-sm border border-[var(--ds-hairline)] bg-[var(--ds-canvas)]">
                {orderedServices.map((svc) => {
                  const ord = orderMap[svc.id] ?? svc.auto_start_order;
                  return (
                    <div
                      key={svc.id}
                      className="flex items-center justify-between gap-2 px-2.5 py-1.5 text-xs"
                    >
                      <div className="min-w-0 flex items-center gap-1.5">
                        <span className="truncate font-medium text-[var(--ds-fg)]">{svc.name}</span>
                        {svc.expected_port && (
                          <span className="font-mono-code text-2xs text-[var(--ds-fg-3)]">
                            :{svc.expected_port}
                          </span>
                        )}
                      </div>
                      <div className="flex shrink-0 items-center gap-1">
                        <button
                          type="button"
                          onClick={() => bumpOrder(svc.id, -1)}
                          title={t('projectDrawer.moveEarlier')}
                          className="flex h-5 w-5 items-center justify-center rounded-sm border border-[var(--ds-hairline)] text-[var(--ds-fg-2)] [@media(hover:hover)]:hover:bg-[var(--ds-hover)] cursor-pointer"
                        >
                          <ArrowUp className="h-2.5 w-2.5" />
                        </button>
                        <input
                          type="number"
                          min={0}
                          value={ord}
                          onChange={(e) =>
                            setOrderMap((prev) => ({
                              ...prev,
                              [svc.id]: Math.max(0, Number.parseInt(e.target.value, 10) || 0),
                            }))
                          }
                          className="h-5 w-11 rounded-sm border border-[var(--ds-hairline-strong)] bg-[var(--ds-input)] px-1 text-center font-mono-code text-2xs text-[var(--ds-fg)] focus:outline-none"
                        />
                        <button
                          type="button"
                          onClick={() => bumpOrder(svc.id, 1)}
                          title={t('projectDrawer.moveLater')}
                          className="flex h-5 w-5 items-center justify-center rounded-sm border border-[var(--ds-hairline)] text-[var(--ds-fg-2)] [@media(hover:hover)]:hover:bg-[var(--ds-hover)] cursor-pointer"
                        >
                          <ArrowDown className="h-2.5 w-2.5" />
                        </button>
                        <ConfirmDeleteButton
                          compact
                          confirmLabel={t('common.confirmRemove')}
                          onConfirm={async () => {
                            try {
                              await api.deleteService(svc.id);
                              onToast(t('projectDrawer.removedModule', { name: svc.name }));
                            } catch (err) {
                              onToast(
                                err instanceof Error ? err.message : t('projectDrawer.removeFailed'),
                                'error',
                              );
                            }
                          }}
                        />
                      </div>
                    </div>
                  );
                })}
              </div>
            </div>
          )}
        </div>

        <FieldLabel label={t('projectDrawer.notesLabel')}>
          <textarea
            rows={3}
            value={notes}
            onChange={(e) => setNotes(e.target.value)}
            placeholder={t('projectDrawer.notesPlaceholder')}
            className="w-full rounded-sm border border-[var(--ds-hairline-strong)] bg-[var(--ds-input)] p-2.5 text-xs text-[var(--ds-fg)] placeholder:text-[var(--ds-fg-3)] focus:border-[var(--ds-fg-2)] focus:outline-none"
          />
        </FieldLabel>

        {editingProject && (
          <div className="rounded-xl bg-[var(--ds-surface)]/55 p-4 ring-1 ring-inset ring-[var(--ds-hairline)] space-y-2.5">
            <div className="flex items-start justify-between gap-3">
              <div className="min-w-0">
                <div className="text-sm font-semibold text-[var(--ds-fg)]">
                  {t('projectDrawer.bundleTitle')}
                </div>
                <p className="mt-0.5 text-xs leading-snug text-[var(--ds-fg-3)]">
                  {t('projectDrawer.bundleDesc')}
                </p>
              </div>
              <Button
                type="button"
                size="xs"
                variant="secondary"
                disabled={exporting}
                onClick={() => void handleExportBundle()}
              >
                <Download className="h-3.5 w-3.5" />
                {exporting
                  ? t('projectDrawer.bundleExporting')
                  : t('projectDrawer.bundleExportBtn')}
              </Button>
            </div>
            <label className="flex items-center gap-2 text-xs text-[var(--ds-fg-2)] cursor-pointer">
              <input
                type="checkbox"
                checked={redactSensitive}
                onChange={(e) => setRedactSensitive(e.target.checked)}
              />
              <span>{t('projectDrawer.bundleRedactLabel')}</span>
            </label>
            {exportReport &&
              (exportReport.redacted_keys.length > 0 || exportReport.warnings.length > 0) && (
                <div className="space-y-1 rounded-md bg-[var(--ds-warn-soft)] px-3 py-2 text-xs text-[var(--ds-warn-text)]">
                  {exportReport.redacted_keys.length > 0 && (
                    <div className="font-mono-code text-2xs">
                      {t('projectDrawer.bundleRedactedSummary', {
                        keys: exportReport.redacted_keys.join(', '),
                      })}
                    </div>
                  )}
                  {exportReport.warnings.map((w, idx) => (
                    <div key={idx}>{w}</div>
                  ))}
                </div>
              )}
          </div>
        )}

        <div className="flex items-center justify-between gap-2 border-t border-[var(--ds-hairline)] pt-4">
          <div>
            {editingProject && (
              <ConfirmDeleteButton
                size="sm"
                label={t('projectDrawer.deleteBtn')}
                confirmLabel={t('projectDrawer.deleteConfirm')}
                onConfirm={handleDelete}
              />
            )}
          </div>
          <div className="flex items-center gap-2">
            <Button type="button" variant="secondary" onClick={onClose}>
              {t('common.cancel')}
            </Button>
            <Button type="submit" variant="accent" disabled={saving}>
              {saving
                ? t('common.saving')
                : editingProject
                  ? t('projectDrawer.saveChanges')
                  : t('projectDrawer.createBtn')}
            </Button>
          </div>
        </div>
      </form>
    </SlideDrawer>
  );
}

export function NewServiceDrawer({
  open,
  projects,
  toolchains,
  initialProjectId,
  onClose,
  onCreated,
  onToast,
}: {
  open: boolean;
  projects: Project[];
  toolchains: Toolchain[];
  initialProjectId?: string | null;
  onClose: () => void;
  onCreated: (serviceId: string) => void;
  onToast: (msg: string, tone?: 'ok' | 'error') => void;
}) {
  const { t } = useI18n();
  const [projectId, setProjectId] = React.useState('');
  const [name, setName] = React.useState('');
  const [kind, setKind] = React.useState<ServiceKind>('node');
  const [rootDir, setRootDir] = React.useState('');
  const [workingDir, setWorkingDir] = React.useState('');
  const [moduleName, setModuleName] = React.useState('');
  const [command, setCommand] = React.useState('');
  const [preCommand, setPreCommand] = React.useState('');
  const [jdkId, setJdkId] = React.useState('');
  const [runtimeId, setRuntimeId] = React.useState('');
  const [jvmArgs, setJvmArgs] = React.useState('');
  const [springProfile, setSpringProfile] = React.useState('');
  const [expectedPort, setExpectedPort] = React.useState('');
  const [saving, setSaving] = React.useState(false);

  React.useEffect(() => {
    if (!open) return;
    const pid =
      initialProjectId && projects.some((p) => p.id === initialProjectId)
        ? initialProjectId
        : projects[0]?.id ?? '';
    const proj = projects.find((p) => p.id === pid);
    setProjectId(pid);
    setName('');
    setKind('node');
    setRootDir(proj?.root_dir ?? '');
    setWorkingDir(proj?.root_dir ?? '');
    setModuleName('');
    setCommand('');
    setPreCommand('');
    setJdkId('');
    setRuntimeId('');
    setJvmArgs('');
    setSpringProfile('');
    setExpectedPort('');
  }, [open, initialProjectId, projects]);

  const runtime = runtimeKind(kind);
  const jdks = toolchains.filter((tc) => tc.kind === 'jdk');

  async function handlePickDir(target: 'root' | 'working') {
    const dir = await pickDirectory(
      target === 'root' ? t('config.pickRootDir') : t('config.pickWorkDir'),
    );
    if (!dir) return;
    if (target === 'root') {
      setRootDir(dir);
      if (!workingDir.trim()) setWorkingDir(dir);
    } else {
      setWorkingDir(dir);
    }
  }

  async function handleSubmit(e: React.FormEvent) {
    e.preventDefault();
    if (!projectId) {
      onToast(t('serviceDrawer.noProject'), 'error');
      return;
    }
    if (!name.trim() || !rootDir.trim() || !command.trim()) {
      onToast(t('serviceDrawer.requiredFields'), 'error');
      return;
    }
    const portNum = expectedPort.trim() ? Number.parseInt(expectedPort.trim(), 10) : null;
    if (portNum !== null && (Number.isNaN(portNum) || portNum < 1 || portNum > 65535)) {
      onToast(t('serviceDrawer.portRange'), 'error');
      return;
    }

    setSaving(true);
    try {
      const created = await api.createService({
        project_id: projectId,
        name: name.trim(),
        kind,
        root_dir: rootDir.trim(),
        working_dir: workingDir.trim() || rootDir.trim(),
        module_name: moduleName.trim(),
        command: command.trim(),
        pre_command: preCommand.trim(),
        jdk_id: kind.startsWith('java_') && jdkId ? jdkId : null,
        runtime_id: runtime && runtimeId ? runtimeId : null,
        jvm_args: jvmArgs.trim(),
        spring_profile: springProfile.trim(),
        expected_port: portNum,
      });
      onToast(t('serviceDrawer.created', { name: created.name }));
      onClose();
      onCreated(created.id);
    } catch (err) {
      onToast(err instanceof Error ? err.message : t('serviceDrawer.createFailed'), 'error');
    } finally {
      setSaving(false);
    }
  }

  const isJava = kind.startsWith('java_');

  return (
    <SlideDrawer
      open={open}
      title={t('serviceDrawer.title')}
      subtitle={t('serviceDrawer.subtitle')}
      widthClass="max-w-[460px]"
      onClose={onClose}
    >
      <form noValidate onSubmit={handleSubmit} className="space-y-3.5">
        <div className="grid grid-cols-2 gap-3">
          <FieldLabel label={t('serviceDrawer.projectLabel')}>
            <SelectField
              value={projectId}
              onChange={(e) => setProjectId(e.target.value)}
            >
              {projects.map((p) => (
                <option key={p.id} value={p.id}>
                  {p.name}
                </option>
              ))}
            </SelectField>
          </FieldLabel>
          <FieldLabel label={t('config.serviceKind')}>
            <SelectField
              value={kind}
              onChange={(e) => {
                setKind(e.target.value as ServiceKind);
                setRuntimeId('');
              }}
            >
              <option value="node">{t('kind.node')}</option>
              <option value="java_maven">{t('kind.java_maven')}</option>
              <option value="java_gradle">{t('kind.java_gradle')}</option>
              <option value="java_jar">{t('kind.java_jar')}</option>
              <option value="python">{t('kind.python')}</option>
              <option value="go">{t('kind.go')}</option>
              <option value="custom">{t('kind.custom')}</option>
            </SelectField>
          </FieldLabel>
        </div>

        <div className="grid grid-cols-3 gap-3">
          <div className="col-span-2">
            <FieldLabel label={t('config.serviceName')} hint={t('common.required')}>
              <input
                autoFocus
                value={name}
                onChange={(e) => setName(e.target.value)}
                placeholder={t('serviceDrawer.namePlaceholder')}
                className={inputClass}
              />
            </FieldLabel>
          </div>
          <FieldLabel label={t('config.expectedPort')} hint={t('common.optional')}>
            <input
              value={expectedPort}
              onChange={(e) => setExpectedPort(e.target.value)}
              placeholder="8080"
              className={`${inputClass} font-mono-code`}
            />
          </FieldLabel>
        </div>

        <FieldLabel label={t('config.rootDir')} hint={t('common.required')}>
          <div className="flex gap-1.5">
            <input
              value={rootDir}
              onChange={(e) => setRootDir(e.target.value)}
              placeholder={t('serviceDrawer.rootPlaceholder')}
              className={`${inputClass} font-mono-code`}
            />
            {isTauriRuntime() && (
              <Button type="button" size="md" variant="secondary" onClick={() => handlePickDir('root')}>
                <FolderOpen className="h-3.5 w-3.5" />
              </Button>
            )}
          </div>
        </FieldLabel>

        <FieldLabel label={t('config.workingDir')} hint={t('serviceDrawer.cwdHint')}>
          <div className="flex gap-1.5">
            <input
              value={workingDir}
              onChange={(e) => setWorkingDir(e.target.value)}
              placeholder={t('serviceDrawer.cwdPlaceholder')}
              className={`${inputClass} font-mono-code`}
            />
            {isTauriRuntime() && (
              <Button type="button" size="md" variant="secondary" onClick={() => handlePickDir('working')}>
                <FolderOpen className="h-3.5 w-3.5" />
              </Button>
            )}
          </div>
        </FieldLabel>

        <FieldLabel label={t('config.startCommand')} hint={t('common.required')}>
          <input
            value={command}
            onChange={(e) => setCommand(e.target.value)}
            placeholder={
              kind === 'node'
                ? 'pnpm run dev'
                : kind === 'java_maven'
                  ? IS_MAC
                    ? './mvnw -pl gateway spring-boot:run'
                    : 'mvnw.cmd -pl gateway spring-boot:run'
                  : kind === 'java_gradle'
                    ? IS_MAC
                      ? './gradlew :api:bootRun'
                      : 'gradlew.bat :api:bootRun'
                    : kind === 'python'
                      ? 'uv run uvicorn app.main:app --reload --port 8000'
                      : kind === 'go'
                        ? 'go run ./cmd/api'
                        : 'java -jar app.jar'
            }
            className={`${inputClass} font-mono-code`}
          />
        </FieldLabel>

        <FieldLabel label={t('config.prebuildCommand')} hint={t('serviceDrawer.prebuildHint')}>
          <input
            value={preCommand}
            onChange={(e) => setPreCommand(e.target.value)}
            placeholder={
              IS_MAC
                ? './mvnw -pl gateway -am install -DskipTests'
                : 'mvnw.cmd -pl gateway -am install -DskipTests'
            }
            className={`${inputClass} font-mono-code`}
          />
        </FieldLabel>

        {runtime && (
          <FieldLabel label={t(`runtime.${runtime}`)} hint={t('common.optional')}>
            <ToolchainSelect
              value={runtimeId}
              onChange={setRuntimeId}
              toolchains={toolchains.filter((tc) => tc.kind === runtime)}
              inherit={
                runtime === 'python'
                  ? t('serviceDrawer.autoPython')
                  : t('serviceDrawer.inheritDefault')
              }
            />
          </FieldLabel>
        )}

        {isJava && (
          <div className="space-y-3 rounded-md border border-[var(--ds-hairline)] bg-[var(--ds-surface)]/45 p-3">
            <div className="grid grid-cols-2 gap-3">
              <FieldLabel label={t('serviceDrawer.jdkOverride')}>
                <SelectField
                  value={jdkId}
                  onChange={(e) => setJdkId(e.target.value)}
                >
                  <option value="">{t('serviceDrawer.inheritDefault')}</option>
                  {jdks.map((tc) => (
                    <option key={tc.id} value={tc.id}>
                      {tc.name} {tc.version ? `(${tc.version})` : ''}
                    </option>
                  ))}
                </SelectField>
              </FieldLabel>
              <FieldLabel label="Spring Profile">
                <input
                  value={springProfile}
                  onChange={(e) => setSpringProfile(e.target.value)}
                  placeholder="dev / local"
                  className={`${inputClass} font-mono-code`}
                />
              </FieldLabel>
            </div>
            <div className="grid grid-cols-2 gap-3">
              <FieldLabel label={t('serviceDrawer.moduleLabel')}>
                <input
                  value={moduleName}
                  onChange={(e) => setModuleName(e.target.value)}
                  placeholder="services/user-service"
                  className={`${inputClass} font-mono-code`}
                />
              </FieldLabel>
              <FieldLabel label={t('config.jvmArgs')}>
                <input
                  value={jvmArgs}
                  onChange={(e) => setJvmArgs(e.target.value)}
                  placeholder="-Xmx512m"
                  className={`${inputClass} font-mono-code`}
                />
              </FieldLabel>
            </div>
          </div>
        )}

        <div className="flex justify-end gap-2 border-t border-[var(--ds-hairline)] pt-4">
          <Button type="button" variant="secondary" onClick={onClose}>
            {t('common.cancel')}
          </Button>
          <Button type="submit" variant="accent" disabled={saving}>
            {saving ? t('serviceDrawer.creating') : t('serviceDrawer.createBtn')}
          </Button>
        </div>
      </form>
    </SlideDrawer>
  );
}

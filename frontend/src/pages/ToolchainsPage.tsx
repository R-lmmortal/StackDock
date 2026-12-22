import React from 'react';
import {
  Cpu,
  Eye,
  EyeOff,
  FolderOpen,
  KeyRound,
  Pencil,
  Plus,
  Radar,
  RefreshCw,
  Star,
} from 'lucide-react';
import {
  api,
  isTauriRuntime,
  pickDirectory,
  type SecretEntryMeta,
  type Toolchain,
  type ToolchainKind,
} from '../api';
import {
  AppleSwitch,
  Button,
  ConfirmDeleteButton,
  CopyButton,
  FieldLabel,
  inputClass,
  SegmentedControl,
  SelectField,
  SlideDrawer,
  Tag,
} from '../components/UiPrimitives';
import { EmptyState } from '../components/EmptyState';
import { useI18n } from '../i18n';
import { IS_MAC } from '../utils/platform';
import { toolchainPlaceholders } from '../utils/toolchainPlaceholders';

function kindLabel(kind: ToolchainKind): string {
  switch (kind) {
    case 'jdk':
      return 'JDK';
    case 'maven':
      return 'Maven';
    case 'gradle':
      return 'Gradle';
    case 'node':
      return 'Node.js';
    case 'python':
      return 'Python';
    case 'go':
      return 'Go';
    case 'adb':
      return 'ADB';
  }
}

function renderBackendBadge(backend: string) {
  if (backend === 'os-keyring') return <Tag tone="ok">OS Keyring</Tag>;
  if (backend === 'aes-256-gcm-file') return <Tag tone="warn">AES-256-GCM</Tag>;
  return <Tag>{backend}</Tag>;
}

export function ToolchainsPage({
  toolchains,
  secrets,
  onOpenAddSecret,
  onDeleteSecret,
  onToast,
}: {
  toolchains: Toolchain[];
  secrets: SecretEntryMeta[];
  onOpenAddSecret: () => void;
  onDeleteSecret: (key: string) => void;
  onToast: (msg: string, tone?: 'ok' | 'error') => void;
}) {
  const { t } = useI18n();
  const [kindFilter, setKindFilter] = React.useState<'all' | ToolchainKind>('all');
  const [detecting, setDetecting] = React.useState(false);

  const [tcDrawerOpen, setTcDrawerOpen] = React.useState(false);
  const [editingTc, setEditingTc] = React.useState<Toolchain | null>(null);
  const [tcKind, setTcKind] = React.useState<ToolchainKind>('jdk');
  const [tcName, setTcName] = React.useState('');
  const [tcVersion, setTcVersion] = React.useState('');
  const [tcHomePath, setTcHomePath] = React.useState('');
  const [tcDefault, setTcDefault] = React.useState(false);
  const [savingTc, setSavingTc] = React.useState(false);

  const [revealed, setRevealed] = React.useState<
    Record<string, { value: string; updatedAt: string }>
  >({});

  React.useEffect(() => {
    setRevealed((prev) => {
      const metaByKey = new Map(secrets.map((s) => [s.key, s.updated_at]));
      let changed = false;
      const next: Record<string, { value: string; updatedAt: string }> = {};
      for (const [k, entry] of Object.entries(prev)) {
        if (metaByKey.get(k) === entry.updatedAt) next[k] = entry;
        else changed = true;
      }
      return changed ? next : prev;
    });
  }, [secrets]);

  const placeholders = React.useMemo(() => toolchainPlaceholders(tcKind, IS_MAC), [tcKind]);
  const jdkCacheDir = IS_MAC ? '~/.jdks' : '%USERPROFILE%\\.jdks';

  const filteredToolchains = React.useMemo(
    () => (kindFilter === 'all' ? toolchains : toolchains.filter((t) => t.kind === kindFilter)),
    [toolchains, kindFilter],
  );

  const counts = React.useMemo(() => {
    const c = { all: toolchains.length, jdk: 0, maven: 0, gradle: 0, node: 0, python: 0, go: 0, adb: 0 };
    for (const tc of toolchains) c[tc.kind] += 1;
    return c;
  }, [toolchains]);

  function openAddToolchain() {
    setEditingTc(null);
    setTcKind(kindFilter === 'all' ? 'jdk' : kindFilter);
    setTcName('');
    setTcVersion('');
    setTcHomePath('');
    setTcDefault(false);
    setTcDrawerOpen(true);
  }

  function openEditToolchain(tc: Toolchain) {
    setEditingTc(tc);
    setTcKind(tc.kind);
    setTcName(tc.name);
    setTcVersion(tc.version);
    setTcHomePath(tc.home_path);
    setTcDefault(tc.is_default);
    setTcDrawerOpen(true);
  }

  async function handleDetect() {
    setDetecting(true);
    try {
      const list = await api.detectToolchains();
      onToast(t('toolchains.detectSuccess', { count: list.length }));
    } catch (err) {
      onToast(err instanceof Error ? err.message : t('toolchains.detectFailed'), 'error');
    } finally {
      setDetecting(false);
    }
  }

  async function handlePickTcDir() {
    const dir = await pickDirectory(t('toolchains.pickDirTitle', { kind: kindLabel(tcKind) }));
    if (dir) {
      setTcHomePath(dir);
      if (!tcName.trim()) {
        const folder = dir.split(/[\\/]/).filter(Boolean).pop();
        if (folder) setTcName(folder);
      }
    }
  }

  async function handleSaveToolchain(e: React.FormEvent) {
    e.preventDefault();
    if (!tcHomePath.trim()) {
      onToast(t('toolchains.homeRequired'), 'error');
      return;
    }
    const finalName =
      tcName.trim() ||
      tcHomePath.trim().split(/[\\/]/).filter(Boolean).pop() ||
      kindLabel(tcKind);
    setSavingTc(true);
    try {
      await api.upsertToolchain({
        id: editingTc?.id ?? null,
        kind: tcKind,
        name: finalName,
        version: tcVersion.trim(),
        home_path: tcHomePath.trim(),
        is_default: tcDefault,
      });
      setTcDrawerOpen(false);
      onToast(editingTc ? t('toolchains.updated') : t('toolchains.added'));
    } catch (err) {
      onToast(err instanceof Error ? err.message : t('toolchains.saveFailed'), 'error');
    } finally {
      setSavingTc(false);
    }
  }

  async function handleSetDefault(tc: Toolchain) {
    try {
      await api.setDefaultToolchain(tc.id);
      onToast(t('toolchains.setDefaultDone', { name: tc.name, kind: kindLabel(tc.kind) }));
    } catch (err) {
      onToast(err instanceof Error ? err.message : t('toolchains.setDefaultFailed'), 'error');
    }
  }

  async function handleDeleteToolchain(tc: Toolchain) {
    try {
      await api.deleteToolchain(tc.id);
      onToast(t('toolchains.deleted', { name: tc.name }));
    } catch (err) {
      onToast(err instanceof Error ? err.message : t('common.deleteFailed'), 'error');
    }
  }

  async function handleToggleReveal(sec: SecretEntryMeta) {
    const cached = revealed[sec.key];
    if (cached && cached.updatedAt === sec.updated_at) {
      setRevealed((prev) => {
        const next = { ...prev };
        delete next[sec.key];
        return next;
      });
      return;
    }
    try {
      const val = await api.revealSecret(sec.key);
      setRevealed((prev) => ({
        ...prev,
        [sec.key]: { value: val, updatedAt: sec.updated_at },
      }));
    } catch (err) {
      onToast(err instanceof Error ? err.message : t('toolchains.revealFailed'), 'error');
    }
  }

  return (
    <div className="h-full overflow-y-auto">
      <div className="space-y-8 px-5 py-5">
        {/* Section 1: JDK & Build Toolchains */}
        <section className="space-y-3.5">
          <div className="flex flex-wrap items-center justify-between gap-3">
            <div className="flex flex-wrap items-center gap-3">
              <div className="flex items-center gap-2">
                <Cpu className="h-4 w-4 text-[var(--ds-fg-2)]" />
                <h2 className="text-sm font-semibold text-[var(--ds-fg)]">
                  {t('toolchains.sectionTitle')}
                </h2>
              </div>

              <SegmentedControl
                size="xs"
                value={kindFilter}
                onChange={setKindFilter}
                options={[
                  { value: 'all', label: t('common.all'), count: counts.all },
                  { value: 'jdk', label: 'JDK', count: counts.jdk },
                  { value: 'maven', label: 'Maven', count: counts.maven },
                  { value: 'gradle', label: 'Gradle', count: counts.gradle },
                  { value: 'node', label: 'Node', count: counts.node },
                  { value: 'python', label: 'Python / Conda', count: counts.python },
                  { value: 'go', label: 'Go', count: counts.go },
                  { value: 'adb', label: 'ADB', count: counts.adb },
                ]}
              />
            </div>

            <div className="flex items-center gap-2">
              <Button size="sm" variant="secondary" disabled={detecting} onClick={handleDetect}>
                {detecting ? (
                  <RefreshCw className="h-3.5 w-3.5 animate-spin" />
                ) : (
                  <Radar className="h-3.5 w-3.5" />
                )}
                {detecting ? t('toolchains.detecting') : t('toolchains.autoDetect')}
              </Button>
              <Button size="sm" variant="accent" onClick={openAddToolchain}>
                <Plus className="h-3.5 w-3.5" />
                {t('toolchains.addManual')}
              </Button>
            </div>
          </div>

          {filteredToolchains.length === 0 ? (
            <div className="rounded-xl bg-[var(--ds-surface)]/45 ring-1 ring-inset ring-[var(--ds-hairline)]">
              <EmptyState
                icon={Cpu}
                title={
                  kindFilter === 'all'
                    ? t('toolchains.emptyAll')
                    : t('toolchains.emptyKind', { kind: kindLabel(kindFilter) })
                }
                hint={t('toolchains.emptyDesc', { jdkCacheDir })}
              >
                <Button size="sm" variant="accent" disabled={detecting} onClick={handleDetect}>
                  <Radar className="h-3.5 w-3.5" />
                  {t('toolchains.autoDetect')}
                </Button>
                <Button size="sm" variant="secondary" onClick={openAddToolchain}>
                  <Plus className="h-3.5 w-3.5" />
                  {t('toolchains.pickDirManual')}
                </Button>
              </EmptyState>
            </div>
          ) : (
            <div
              className="shadow-[var(--ds-card-shadow)] overflow-hidden rounded-xl bg-[var(--ds-surface)]/45 ring-1 ring-inset ring-[var(--ds-hairline)]"
            >
              <div className="overflow-x-auto">
                <table className="w-full min-w-[480px] border-collapse text-left text-sm">
                  <thead>
                    <tr className="border-b border-[var(--ds-hairline)] text-2xs font-medium text-[var(--ds-fg-3)]">
                      <th className="w-px whitespace-nowrap py-2.5 pl-4 pr-2.5 font-medium">{t('toolchains.colKind')}</th>
                      <th className="w-px whitespace-nowrap px-2.5 py-2.5 font-medium">{t('toolchains.colName')}</th>
                      <th className="w-px whitespace-nowrap px-2.5 py-2.5 font-medium">{t('toolchains.colVersion')}</th>
                      <th className="w-full px-2.5 py-2.5 font-medium">{t('toolchains.colHome')}</th>
                      <th className="w-px whitespace-nowrap py-2.5 pl-2.5 pr-4 text-right font-medium">{t('toolchains.colActions')}</th>
                    </tr>
                  </thead>
                  <tbody className="divide-y divide-[var(--ds-hairline)]">
                    {filteredToolchains.map((tc) => (
                      <tr
                        key={tc.id}
                        className="[@media(hover:hover)]:hover:bg-[var(--ds-hover)] transition-colors duration-100"
                      >
                        <td className="w-px whitespace-nowrap py-3 pl-4 pr-2.5">
                          <Tag tone={tc.kind === 'jdk' ? 'warn' : tc.kind === 'node' ? 'ok' : 'accent'}>
                            {kindLabel(tc.kind)}
                          </Tag>
                        </td>
                        <td className="w-px whitespace-nowrap px-2.5 py-3">
                          <div className="flex items-center gap-2">
                            <span className="font-medium text-[var(--ds-fg)]">{tc.name}</span>
                            {tc.is_default && <Tag tone="ok">{t('toolchains.globalDefaultBadge')}</Tag>}
                          </div>
                        </td>
                        <td className="w-px whitespace-nowrap px-2.5 py-3 tabular-nums font-mono-code text-xs text-[var(--ds-fg-2)]">
                          {tc.version || '-'}
                        </td>
                        <td className="w-full max-w-0 truncate px-2.5 py-3 font-mono-code text-xs text-[var(--ds-fg-3)] selectable">
                          <span title={tc.home_path}>{tc.home_path}</span>
                        </td>
                        <td className="w-px whitespace-nowrap py-2.5 pl-2.5 pr-4">
                          <div className="flex items-center justify-end gap-1">
                            {!tc.is_default && (
                              <Button
                                size="xs"
                                variant="ghost"
                                onClick={() => handleSetDefault(tc)}
                              >
                                <Star className="h-3 w-3" />
                                {t('toolchains.setDefaultBtn')}
                              </Button>
                            )}
                            {isTauriRuntime() && (
                              <Button
                                size="xs"
                                variant="ghost"
                                onClick={() =>
                                  api
                                    .openPathInExplorer(tc.home_path)
                                    .catch((e) =>
                                      onToast(
                                        e instanceof Error ? e.message : t('toolchains.openFailed'),
                                        'error',
                                      ),
                                    )
                                }
                                title={t('common.openDir')}
                                aria-label={t('common.openDir')}
                                className="px-2"
                              >
                                <FolderOpen className="h-3.5 w-3.5" />
                              </Button>
                            )}
                            <Button
                              size="xs"
                              variant="ghost"
                              onClick={() => openEditToolchain(tc)}
                              title={t('common.edit')}
                              aria-label={t('common.edit')}
                              className="px-2"
                            >
                              <Pencil className="h-3.5 w-3.5" />
                            </Button>
                            <ConfirmDeleteButton
                              compact
                              confirmLabel={t('common.confirmRemove')}
                              onConfirm={() => handleDeleteToolchain(tc)}
                            />
                          </div>
                        </td>
                      </tr>
                    ))}
                  </tbody>
                </table>
              </div>
            </div>
          )}
        </section>

        {/* Section 2: OS Keyring Secrets Vault */}
        <section className="space-y-3.5">
          <div className="flex flex-wrap items-center justify-between gap-3">
            <div className="flex flex-wrap items-center gap-2.5">
              <KeyRound className="h-4 w-4 text-[var(--ds-fg-2)]" />
              <h2 className="text-sm font-semibold text-[var(--ds-fg)]">
                {t('toolchains.vaultTitle')}
              </h2>
              <Tag tone="neutral">{secrets.length}</Tag>
              <span className="hidden text-xs text-[var(--ds-fg-3)] sm:inline">
                {t('toolchains.vaultHintPre')}
                <code className="rounded-sm bg-[var(--ds-surface)] px-1.5 py-0.5 font-mono-code text-2xs">
                  {'{{secret:KEY}}'}
                </code>
                {t('toolchains.vaultHintPost')}
              </span>
            </div>
            <Button size="sm" variant="secondary" onClick={onOpenAddSecret}>
              <Plus className="h-3.5 w-3.5" />
              {t('toolchains.addSecret')}
            </Button>
          </div>

          {secrets.length === 0 ? (
            <div className="rounded-xl bg-[var(--ds-surface)]/45 ring-1 ring-inset ring-[var(--ds-hairline)]">
              <EmptyState
                icon={KeyRound}
                title={t('toolchains.vaultEmptyTitle')}
                hint={t('toolchains.vaultEmptyDesc')}
              />
            </div>
          ) : (
            <div
              className="shadow-[var(--ds-card-shadow)] overflow-hidden rounded-xl bg-[var(--ds-surface)]/45 ring-1 ring-inset ring-[var(--ds-hairline)]"
            >
              <div className="overflow-x-auto">
                <table className="w-full min-w-[540px] border-collapse text-left text-sm">
                  <thead>
                    <tr className="border-b border-[var(--ds-hairline)] text-2xs font-medium text-[var(--ds-fg-3)]">
                      <th className="py-2.5 pl-5 pr-3 font-medium">{t('toolchains.colKey')}</th>
                      <th className="px-3 py-2.5 font-medium">{t('toolchains.colLabel')}</th>
                      <th className="px-3 py-2.5 font-medium">{t('toolchains.colBackend')}</th>
                      <th className="px-3 py-2.5 font-medium">{t('toolchains.colContent')}</th>
                      <th className="py-2.5 pl-3 pr-5 text-right font-medium">{t('toolchains.colActions')}</th>
                    </tr>
                  </thead>
                  <tbody className="divide-y divide-[var(--ds-hairline)]">
                    {secrets.map((sec) => {
                      const entry = revealed[sec.key];
                      const plain = entry?.updatedAt === sec.updated_at ? entry.value : undefined;
                      return (
                        <tr
                          key={sec.key}
                          className="[@media(hover:hover)]:hover:bg-[var(--ds-hover)] transition-colors duration-100"
                        >
                          <td className="py-3 pl-5 pr-3">
                            <code className="rounded-sm bg-[var(--ds-canvas)] px-2 py-0.5 font-mono-code text-xs text-[var(--ds-fg)]">
                              {sec.key}
                            </code>
                          </td>
                          <td className="px-3 py-3 text-[var(--ds-fg-2)]">{sec.label}</td>
                          <td className="px-3 py-3">{renderBackendBadge(sec.backend)}</td>
                          <td className="px-3 py-3 font-mono-code text-xs text-[var(--ds-fg-2)] selectable">
                            {plain !== undefined ? (
                              plain
                            ) : (
                              <span className="tracking-widest text-[var(--ds-fg-3)]">••••••••••••</span>
                            )}
                          </td>
                          <td className="py-2.5 pl-3 pr-5">
                            <div className="flex items-center justify-end gap-1">
                              <Button
                                size="xs"
                                variant="ghost"
                                onClick={() => handleToggleReveal(sec)}
                              >
                                {plain !== undefined ? (
                                  <EyeOff className="h-3.5 w-3.5" />
                                ) : (
                                  <Eye className="h-3.5 w-3.5" />
                                )}
                                {plain !== undefined ? t('toolchains.hide') : t('toolchains.reveal')}
                              </Button>
                              {plain !== undefined && <CopyButton text={plain} compact />}
                              <ConfirmDeleteButton
                                compact
                                confirmLabel={t('common.confirmDelete')}
                                onConfirm={() => onDeleteSecret(sec.key)}
                              />
                            </div>
                          </td>
                        </tr>
                      );
                    })}
                  </tbody>
                </table>
              </div>
            </div>
          )}
        </section>
      </div>

      {/* Add / Edit Toolchain Drawer */}
      <SlideDrawer
        open={tcDrawerOpen}
        title={editingTc ? t('toolchains.drawerEditTitle') : t('toolchains.drawerAddTitle')}
        subtitle={t('toolchains.drawerSubtitle')}
        onClose={() => setTcDrawerOpen(false)}
      >
        <form noValidate onSubmit={handleSaveToolchain} className="space-y-4">
          <FieldLabel label={t('toolchains.kindField')}>
            <SelectField
              value={tcKind}
              onChange={(e) => setTcKind(e.target.value as ToolchainKind)}
            >
              <option value="jdk">JDK (Java Development Kit)</option>
              <option value="maven">Apache Maven</option>
              <option value="gradle">Gradle</option>
              <option value="node">Node.js</option>
              <option value="python">{t('toolchains.pythonOption')}</option>
              <option value="go">Go</option>
              <option value="adb">ADB (Android Debug Bridge)</option>
            </SelectField>
          </FieldLabel>

          <FieldLabel label={tcKind === 'adb' ? t('toolchains.adbHome') : t('toolchains.homeField')} hint={t('common.required')}>
            <div className="flex gap-1.5">
              <input
                autoFocus
                value={tcHomePath}
                onChange={(e) => setTcHomePath(e.target.value)}
                placeholder={t('toolchains.homePlaceholder', { example: placeholders.home })}
                className={`${inputClass} font-mono-code`}
              />
              {isTauriRuntime() && (
                <Button type="button" size="md" variant="secondary" onClick={handlePickTcDir}>
                  <FolderOpen className="h-3.5 w-3.5" />
                </Button>
              )}
            </div>
          </FieldLabel>

          <div className="grid grid-cols-2 gap-3">
            <FieldLabel label={t('toolchains.nameField')} hint={t('toolchains.nameHint')}>
              <input
                value={tcName}
                onChange={(e) => setTcName(e.target.value)}
                placeholder={placeholders.name}
                className={inputClass}
              />
            </FieldLabel>
            <FieldLabel label={t('toolchains.versionField')} hint={t('toolchains.versionHint')}>
              <input
                value={tcVersion}
                onChange={(e) => setTcVersion(e.target.value)}
                placeholder={placeholders.version}
                className={`${inputClass} font-mono-code`}
              />
            </FieldLabel>
          </div>

          <div className="flex items-center justify-between rounded-lg bg-[var(--ds-surface)]/55 px-4 py-3">
            <span className="text-sm font-medium text-[var(--ds-fg)]">
              {t('toolchains.setGlobalDefault')}
            </span>
            <AppleSwitch
              checked={tcDefault}
              onChange={setTcDefault}
              label={t('toolchains.setGlobalDefault')}
            />
          </div>

          <div className="flex justify-end gap-2 border-t border-[var(--ds-hairline)] pt-4">
            <Button type="button" variant="secondary" onClick={() => setTcDrawerOpen(false)}>
              {t('common.cancel')}
            </Button>
            <Button type="submit" variant="accent" disabled={savingTc}>
              {savingTc ? t('toolchains.saving') : t('toolchains.saveBtn')}
            </Button>
          </div>
        </form>
      </SlideDrawer>
    </div>
  );
}

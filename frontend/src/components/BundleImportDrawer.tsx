import React from 'react';
import {
  AlertTriangle,
  CheckCircle2,
  FileUp,
  FolderOpen,
  KeyRound,
  PackageOpen,
} from 'lucide-react';
import {
  api,
  isTauriRuntime,
  pickDirectory,
  pickOpenBundlePath,
  type BundleImportPreview,
  type ServiceKind,
} from '../api';
import {
  Button,
  FieldLabel,
  inputClass,
  ServiceIconBadge,
  SlideDrawer,
  Tag,
} from './UiPrimitives';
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

export function BundleImportDrawer({
  open,
  onClose,
  onImported,
  onToast,
}: {
  open: boolean;
  onClose: () => void;
  onImported: (firstServiceId?: string) => void;
  onToast: (msg: string, tone?: 'ok' | 'error') => void;
}) {
  const { t } = useI18n();
  const [bundlePath, setBundlePath] = React.useState('');
  const [targetRootDir, setTargetRootDir] = React.useState('');
  const [projectName, setProjectName] = React.useState('');
  const [preview, setPreview] = React.useState<BundleImportPreview | null>(null);
  const [loading, setLoading] = React.useState(false);
  const [importing, setImporting] = React.useState(false);
  const previewSeqRef = React.useRef(0);
  const openRef = React.useRef(open);
  openRef.current = open;

  React.useEffect(() => {
    previewSeqRef.current += 1;
    if (!open) return;
    setBundlePath('');
    setTargetRootDir('');
    setProjectName('');
    setPreview(null);
    setLoading(false);
    setImporting(false);
  }, [open]);

  const loadPreview = React.useCallback(
    async (filePath: string) => {
      const clean = filePath.trim();
      if (!clean) return;
      const seq = ++previewSeqRef.current;
      setLoading(true);
      try {
        const res = await api.previewProjectBundle(clean);
        if (!openRef.current || seq !== previewSeqRef.current) return;
        setPreview(res);
        setProjectName(res.project_name);
      } catch (err) {
        if (!openRef.current || seq !== previewSeqRef.current) return;
        setPreview(null);
        onToast(err instanceof Error ? err.message : t('bundle.previewFailed'), 'error');
      } finally {
        if (openRef.current && seq === previewSeqRef.current) {
          setLoading(false);
        }
      }
    },
    [onToast, t],
  );

  async function handlePickBundle() {
    if (!isTauriRuntime()) {
      const demo = 'E:\\work\\commerce.stackdock.json';
      setBundlePath(demo);
      await loadPreview(demo);
      return;
    }
    const picked = await pickOpenBundlePath();
    if (picked) {
      setBundlePath(picked);
      await loadPreview(picked);
    }
  }

  async function handlePickTargetDir() {
    if (!isTauriRuntime()) {
      setTargetRootDir('E:\\work\\commerce-local');
      return;
    }
    const picked = await pickDirectory(t('bundle.pickTargetDirTitle'));
    if (picked) setTargetRootDir(picked);
  }

  async function handleImport() {
    if (!preview || !bundlePath.trim() || !targetRootDir.trim()) return;
    setImporting(true);
    try {
      const res = await api.importProjectBundle(
        bundlePath.trim(),
        targetRootDir.trim(),
        projectName.trim() || null,
      );
      const extra =
        res.missing_secrets.length > 0
          ? t('bundle.importedWithMissingSecrets', {
              name: res.project.name,
              count: res.services.length,
              missing: res.missing_secrets.length,
            })
          : t('bundle.importedOk', {
              name: res.project.name,
              count: res.services.length,
            });
      onToast(extra);
      onClose();
      onImported(res.services[0]?.id);
    } catch (err) {
      onToast(err instanceof Error ? err.message : t('bundle.importFailed'), 'error');
    } finally {
      setImporting(false);
    }
  }

  return (
    <SlideDrawer
      open={open}
      title={t('bundle.importTitle')}
      subtitle={t('bundle.importSubtitle')}
      widthClass="max-w-[580px]"
      onClose={onClose}
    >
      <div className="space-y-5">
        <FieldLabel label={t('bundle.fileLabel')} hint={t('bundle.fileHint')}>
          <div className="flex gap-2">
            <input
              value={bundlePath}
              onChange={(e) => setBundlePath(e.target.value)}
              onKeyDown={(e) => {
                if (e.key === 'Enter') {
                  e.preventDefault();
                  void loadPreview(bundlePath);
                }
              }}
              placeholder={t('bundle.filePlaceholder')}
              className={`${inputClass} font-mono-code`}
            />
            <Button type="button" size="md" variant="secondary" onClick={handlePickBundle}>
              <FileUp className="h-3.5 w-3.5" />
              {t('common.browse')}
            </Button>
          </div>
        </FieldLabel>

        {!preview && !loading && (
          <button
            type="button"
            onClick={handlePickBundle}
            className="flex w-full flex-col items-center justify-center rounded-xl border border-dashed border-[var(--ds-hairline-strong)] bg-[var(--ds-surface)]/35 px-6 py-10 text-center [@media(hover:hover)]:hover:bg-[var(--ds-surface)]/65 transition-colors cursor-pointer"
          >
            <span className="flex h-11 w-11 items-center justify-center rounded-xl bg-[var(--ds-accent-soft)] text-[var(--ds-accent-text)]">
              <PackageOpen className="h-5 w-5" />
            </span>
            <p className="mt-3 text-sm font-semibold text-[var(--ds-fg)]">
              {t('bundle.dropTitle')}
            </p>
            <p className="mt-1 text-xs text-[var(--ds-fg-3)]">{t('bundle.dropDesc')}</p>
          </button>
        )}

        {loading && (
          <p className="py-6 text-center text-sm text-[var(--ds-fg-3)]">{t('bundle.loading')}</p>
        )}

        {preview && (
          <>
            <div className="rounded-xl bg-[var(--ds-surface)]/55 p-4 ring-1 ring-inset ring-[var(--ds-hairline)] space-y-3.5">
              <div className="flex flex-wrap items-center justify-between gap-2 text-xs text-[var(--ds-fg-2)]">
                <span className="font-semibold text-[var(--ds-fg)]">
                  {t('bundle.previewSummary', {
                    services: preview.service_count,
                    sets: preview.set_count,
                    envs: preview.env_count,
                    probes: preview.probe_count,
                  })}
                </span>
                <Tag tone="neutral">v{preview.schema_version}</Tag>
              </div>

              <FieldLabel label={t('import.projectNameLabel')}>
                <input
                  value={projectName}
                  onChange={(e) => setProjectName(e.target.value)}
                  className={inputClass}
                />
              </FieldLabel>

              <FieldLabel label={t('bundle.targetDirLabel')} hint={t('common.required')}>
                <div className="flex gap-2">
                  <input
                    value={targetRootDir}
                    onChange={(e) => setTargetRootDir(e.target.value)}
                    placeholder={t('import.dirPlaceholder', {
                      path: IS_MAC ? '~/Projects/mall-platform' : 'E:\\Project\\mall-platform',
                    })}
                    className={`${inputClass} font-mono-code`}
                  />
                  <Button type="button" size="md" variant="secondary" onClick={handlePickTargetDir}>
                    <FolderOpen className="h-3.5 w-3.5" />
                    {t('common.browse')}
                  </Button>
                </div>
              </FieldLabel>
            </div>

            {preview.missing_secrets.length > 0 && (
              <div className="rounded-lg bg-[var(--ds-warn-soft)] px-4 py-3 text-xs text-[var(--ds-warn-text)] space-y-1.5">
                <div className="flex items-center gap-2 font-semibold">
                  <KeyRound className="h-3.5 w-3.5 shrink-0" />
                  <span>
                    {t('bundle.missingSecretsTitle', { count: preview.missing_secrets.length })}
                  </span>
                </div>
                <div className="flex flex-wrap gap-1.5">
                  {preview.missing_secrets.map((k) => (
                    <span
                      key={k}
                      className="rounded-sm bg-[var(--ds-canvas)]/70 px-2 py-0.5 font-mono-code text-2xs"
                    >
                      {`{{secret:${k}}}`}
                    </span>
                  ))}
                </div>
                <p className="text-2xs opacity-90">{t('bundle.missingSecretsHint')}</p>
              </div>
            )}

            {preview.toolchain_matches.length > 0 && (
              <div className="space-y-1.5">
                <span className="text-xs font-semibold text-[var(--ds-fg)]">
                  {t('bundle.toolchainMatchTitle')}
                </span>
                <div className="divide-y divide-[var(--ds-hairline)] rounded-lg bg-[var(--ds-surface)]/45 ring-1 ring-inset ring-[var(--ds-hairline)]">
                  {preview.toolchain_matches.map((m, i) => (
                    <div
                      key={`${m.target}-${i}`}
                      className="flex items-center justify-between gap-2 px-3 py-2 text-xs"
                    >
                      <div className="min-w-0 truncate text-[var(--ds-fg-2)]">
                        <span className="font-mono-code text-2xs text-[var(--ds-fg-3)]">
                          {m.target}
                        </span>{' '}
                        · {m.requested}
                      </div>
                      {m.matched_name ? (
                        <span className="inline-flex shrink-0 items-center gap-1 text-[var(--ds-ok-text)]">
                          <CheckCircle2 className="h-3.5 w-3.5" />
                          {m.matched_name}
                        </span>
                      ) : (
                        <Tag tone="warn">{t('bundle.toolchainFallback')}</Tag>
                      )}
                    </div>
                  ))}
                </div>
              </div>
            )}

            {preview.warnings.length > 0 && (
              <div className="rounded-lg bg-[var(--ds-warn-soft)] px-4 py-3 text-xs text-[var(--ds-warn-text)] space-y-1">
                {preview.warnings.map((w, idx) => (
                  <div key={idx} className="flex items-start gap-2">
                    <AlertTriangle className="mt-0.5 h-3.5 w-3.5 shrink-0" />
                    <span>{w}</span>
                  </div>
                ))}
              </div>
            )}

            <div className="space-y-2">
              <span className="text-xs font-semibold text-[var(--ds-fg)]">
                {t('bundle.servicesListTitle', { count: preview.services.length })}
              </span>
              <div className="space-y-1.5">
                {preview.services.map((svc, idx) => (
                  <div
                    key={`${svc.name}-${idx}`}
                    className="flex items-center justify-between gap-2 rounded-md bg-[var(--ds-surface)]/45 px-3 py-2 ring-1 ring-inset ring-[var(--ds-hairline)]"
                  >
                    <div className="flex min-w-0 items-center gap-2.5">
                      <ServiceIconBadge kind={svc.kind} size="sm" />
                      <div className="min-w-0">
                        <div className="flex items-center gap-2">
                          <span className="truncate text-xs font-semibold text-[var(--ds-fg)]">
                            {svc.name}
                          </span>
                          <Tag tone="neutral">{kindLabel(svc.kind)}</Tag>
                          {svc.expected_port && (
                            <span className="font-mono-code text-2xs text-[var(--ds-fg-3)]">
                              :{svc.expected_port}
                            </span>
                          )}
                        </div>
                        <div className="truncate font-mono-code text-2xs text-[var(--ds-fg-3)]">
                          {svc.working_rel} · {svc.command}
                        </div>
                      </div>
                    </div>
                  </div>
                ))}
              </div>
            </div>
          </>
        )}

        <div className="flex justify-end gap-2 border-t border-[var(--ds-hairline)] pt-4">
          <Button type="button" variant="secondary" onClick={onClose}>
            {t('common.cancel')}
          </Button>
          <Button
            type="button"
            variant="accent"
            disabled={!preview || !targetRootDir.trim() || importing}
            onClick={() => void handleImport()}
          >
            {importing ? t('import.importing') : t('bundle.importSubmitBtn')}
          </Button>
        </div>
      </div>
    </SlideDrawer>
  );
}

import type { DockState } from './useDockState';
import { ArrowRight, Check, Cpu, FileUp, FolderPlus, Plus } from 'lucide-react';
import { useI18n } from '../../i18n';

export function Welcome({
  onOpenImport,
  onOpenBundleImport,
  onOpenNewProject,
  onDetectToolchains,
  jdks,
}: DockState) {
  const { t } = useI18n();
  return (
    <>
      <div className="flex h-full flex-col items-center justify-center overflow-y-auto px-6 py-10">
        <div className="w-full max-w-[540px] space-y-6">
          <div className="space-y-2.5 text-center">
            <div className="shadow-[var(--ds-card-shadow)] mx-auto flex h-12 w-12 items-center justify-center rounded-xl bg-[var(--ds-surface)] ring-1 ring-inset ring-[var(--ds-hairline-strong)]">
              <svg width="24" height="24" viewBox="0 0 24 24" fill="none" aria-hidden="true">
                <rect x="3" y="3" width="7.5" height="7.5" rx="2.2" fill="currentColor" />
                <rect x="13.5" y="3" width="7.5" height="7.5" rx="2.2" fill="var(--ds-ok)" />
                <rect
                  x="3"
                  y="13.5"
                  width="7.5"
                  height="7.5"
                  rx="2.2"
                  fill="currentColor"
                  fillOpacity="0.65"
                />
                <rect
                  x="13.5"
                  y="13.5"
                  width="7.5"
                  height="7.5"
                  rx="2.2"
                  fill="currentColor"
                  fillOpacity="0.32"
                />
              </svg>
            </div>
            <h2 className="text-xl font-semibold text-[var(--ds-fg)]">{t('dock.welcomeTitle')}</h2>
            <p className="mx-auto max-w-[430px] text-sm leading-relaxed text-[var(--ds-fg-2)]">
              {t('dock.welcomeDesc')}
            </p>
          </div>

          {/* Focal Primary Action Card */}
          <button
            type="button"
            onClick={() => onOpenImport(null)}
            className="shadow-[var(--ds-card-shadow)] group flex w-full items-center justify-between gap-4 rounded-xl bg-[var(--ds-surface)] p-5 text-left ring-1 ring-inset ring-[var(--ds-hairline-strong)] active:scale-[0.99] transition-[transform,background-color] duration-150 [@media(hover:hover)]:hover:bg-[var(--ds-surface-raised)] cursor-pointer"
          >
            <div className="flex min-w-0 items-center gap-4">
              <span className="flex h-11 w-11 shrink-0 items-center justify-center rounded-lg bg-[var(--ds-accent-soft)] text-[var(--ds-accent-text)]">
                <FolderPlus className="h-5 w-5" />
              </span>
              <div className="min-w-0">
                <div className="text-base font-semibold text-[var(--ds-fg)]">
                  {t('dock.welcomeScanTitle')}
                </div>
                <div className="mt-1 text-xs text-[var(--ds-fg-3)]">
                  {t('dock.welcomeScanHint')}
                </div>
              </div>
            </div>
            <span className="inline-flex h-8 shrink-0 items-center gap-1 rounded-md bg-[var(--ds-accent)] px-3.5 text-sm font-medium text-white shadow-xs transition-transform duration-150 group-hover:translate-x-0.5">
              {t('dock.welcomePickDir')}
              <ArrowRight className="h-3.5 w-3.5" />
            </span>
          </button>

          {/* Two calm secondary utility cards */}
          <div className="grid grid-cols-1 gap-3 sm:grid-cols-2">
            <button
              type="button"
              onClick={onDetectToolchains}
              className="shadow-[var(--ds-card-shadow)] flex items-start gap-3.5 rounded-xl bg-[var(--ds-surface)]/55 p-4 text-left ring-1 ring-inset ring-[var(--ds-hairline)] active:scale-[0.985] transition-[transform,background-color] duration-150 [@media(hover:hover)]:hover:bg-[var(--ds-surface)] cursor-pointer"
            >
              <span
                className={`flex h-9 w-9 shrink-0 items-center justify-center rounded-md ${
                  jdks.length > 0
                    ? 'bg-[var(--ds-ok-soft)] text-[var(--ds-ok-text)]'
                    : 'bg-[var(--ds-warn-soft)] text-[var(--ds-warn-text)]'
                }`}
              >
                {jdks.length > 0 ? <Check className="h-4 w-4" /> : <Cpu className="h-4 w-4" />}
              </span>
              <div className="min-w-0">
                <div className="text-sm font-semibold text-[var(--ds-fg)]">
                  {jdks.length > 0
                    ? t('dock.welcomeJdkDetected', { count: jdks.length })
                    : t('dock.welcomeJdkDetect')}
                </div>
                <p className="mt-0.5 text-xs leading-snug text-[var(--ds-fg-3)]">
                  {jdks.length > 0 ? t('dock.welcomeJdkRescanHint') : t('dock.welcomeJdkScanHint')}
                </p>
              </div>
            </button>

            <button
              type="button"
              onClick={onOpenNewProject}
              className="shadow-[var(--ds-card-shadow)] flex items-start gap-3.5 rounded-xl bg-[var(--ds-surface)]/55 p-4 text-left ring-1 ring-inset ring-[var(--ds-hairline)] active:scale-[0.985] transition-[transform,background-color] duration-150 [@media(hover:hover)]:hover:bg-[var(--ds-surface)] cursor-pointer"
            >
              <span className="flex h-9 w-9 shrink-0 items-center justify-center rounded-md bg-[var(--ds-surface-raised)] text-[var(--ds-fg-2)]">
                <Plus className="h-4 w-4" />
              </span>
              <div className="min-w-0">
                <div className="text-sm font-semibold text-[var(--ds-fg)]">
                  {t('dock.welcomeManualTitle')}
                </div>
                <p className="mt-0.5 text-xs leading-snug text-[var(--ds-fg-3)]">
                  {t('dock.welcomeManualHint')}
                </p>
              </div>
            </button>
          </div>

          <div className="text-center">
            <button
              type="button"
              onClick={onOpenBundleImport}
              className="inline-flex items-center gap-1.5 text-xs text-[var(--ds-fg-3)] [@media(hover:hover)]:hover:text-[var(--ds-fg)] transition-colors cursor-pointer"
            >
              <FileUp className="h-3.5 w-3.5" />
              <span>{t('dock.welcomeImportBundle')}</span>
            </button>
          </div>
        </div>
      </div>
    </>
  );
}

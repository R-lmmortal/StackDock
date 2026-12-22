import React from 'react';
import { ChevronDown, Hammer, Package, Play, RefreshCw, Sparkles } from 'lucide-react';
import { type BuildAction, type Service } from '../../api';
import { useI18n } from '../../i18n';

// =============================================================================

export function BuildActionMenu({
  service,
  isRunning,
  onAction,
}: {
  service: Service;
  isRunning: boolean;
  onAction: (action: BuildAction) => void;
}) {
  const { t } = useI18n();
  const [open, setOpen] = React.useState(false);
  const wrapRef = React.useRef<HTMLDivElement | null>(null);

  React.useEffect(() => {
    if (!open) return;
    const onPointerDown = (e: MouseEvent) => {
      if (wrapRef.current && !wrapRef.current.contains(e.target as Node)) {
        setOpen(false);
      }
    };
    const onKey = (e: KeyboardEvent) => {
      if (e.key === 'Escape') setOpen(false);
    };
    window.addEventListener('mousedown', onPointerDown);
    window.addEventListener('keydown', onKey);
    return () => {
      window.removeEventListener('mousedown', onPointerDown);
      window.removeEventListener('keydown', onKey);
    };
  }, [open]);

  const isJava = service.kind === 'java_maven' || service.kind === 'java_gradle';
  const isPython = service.kind === 'python';
  const isGo = service.kind === 'go';
  const refreshHint =
    service.kind === 'java_gradle'
      ? '--refresh-dependencies'
      : service.kind === 'java_maven'
        ? t('build.mvnRefreshHint')
        : isPython
          ? t('build.pyRefreshHint')
          : isGo
            ? t('build.goRefreshHint')
            : t('build.nodeRefreshHint');
  const packageLabel =
    service.kind === 'java_gradle'
      ? t('build.gradlePackage')
      : service.kind === 'java_maven'
        ? t('build.mavenPackage')
        : isPython
          ? t('build.pyPackage')
          : isGo
            ? t('build.goPackage')
            : t('build.nodePackage');

  return (
    <div ref={wrapRef} className="relative">
      <button
        type="button"
        onClick={() => setOpen((v) => !v)}
        aria-label={t('build.button')}
        aria-haspopup="menu"
        aria-expanded={open}
        title={t('build.title')}
        className="shadow-[var(--ds-card-shadow)] inline-flex h-8 items-center gap-1.5 rounded-md bg-[var(--ds-surface-raised)] px-2.5 text-xs font-medium leading-none text-[var(--ds-fg)] ring-1 ring-inset ring-[var(--ds-control-border)] [@media(hover:hover)]:hover:bg-[var(--ds-surface)] active:scale-[0.97] transition-[transform,background-color] duration-150 cursor-pointer"
      >
        <Hammer className="h-3.5 w-3.5 text-[var(--ds-fg-2)]" />
        <span>{t('build.button')}</span>
        <ChevronDown
          className={`h-3.5 w-3.5 text-[var(--ds-fg-3)] transition-transform duration-150 ${
            open ? 'rotate-180' : ''
          }`}
        />
      </button>

      {open && (
        <div
          role="menu"
          className="mac-glass shadow-[var(--ds-workspace-shadow)] animate-toast-in absolute right-0 z-40 mt-1.5 w-[248px] overflow-hidden rounded-lg border border-[var(--ds-hairline-strong)] p-1.5 text-xs"
        >
          <button
            type="button"
            role="menuitem"
            onClick={() => {
              setOpen(false);
              onAction(isRunning ? 'build_and_restart' : 'build_and_start');
            }}
            className="flex w-full items-start gap-2.5 rounded-sm px-2.5 py-2 text-left text-[var(--ds-fg)] [@media(hover:hover)]:hover:bg-[var(--ds-hover)] cursor-pointer"
          >
            <Play className="mt-0.5 h-3.5 w-3.5 shrink-0 text-[var(--ds-ok-text)]" />
            <div className="min-w-0">
              <div className="font-medium">
                {isRunning ? t('row.buildAndRestart') : t('row.buildAndStart')}
              </div>
              <div className="text-2xs text-[var(--ds-fg-3)]">{t('build.chainHint')}</div>
            </div>
          </button>

          <button
            type="button"
            role="menuitem"
            onClick={() => {
              setOpen(false);
              onAction(isRunning ? 'refresh_and_restart' : 'refresh_deps');
            }}
            className="flex w-full items-start gap-2.5 rounded-sm px-2.5 py-2 text-left text-[var(--ds-fg)] [@media(hover:hover)]:hover:bg-[var(--ds-hover)] cursor-pointer"
          >
            <RefreshCw className="mt-0.5 h-3.5 w-3.5 shrink-0 text-[var(--ds-accent-text)]" />
            <div className="min-w-0">
              <div className="font-medium">
                {isRunning ? t('header.refreshAndRestart') : t('row.refreshDepsBuild')}
              </div>
              <div className="text-2xs text-[var(--ds-fg-3)]">{refreshHint}</div>
            </div>
          </button>

          <div className="my-1 h-px bg-[var(--ds-hairline)]" />

          {!isRunning && (
            <button
              type="button"
              role="menuitem"
              onClick={() => {
                setOpen(false);
                onAction('prebuild');
              }}
              className="flex w-full items-center gap-2.5 rounded-sm px-2.5 py-1.5 text-left text-[var(--ds-fg-2)] [@media(hover:hover)]:hover:bg-[var(--ds-hover)] [@media(hover:hover)]:hover:text-[var(--ds-fg)] cursor-pointer"
            >
              <Hammer className="h-3.5 w-3.5 shrink-0" />
              <span>{t('build.onlyPrebuild')}</span>
            </button>
          )}

          {isJava && !isRunning && (
            <button
              type="button"
              role="menuitem"
              onClick={() => {
                setOpen(false);
                onAction('clean');
              }}
              className="flex w-full items-center gap-2.5 rounded-sm px-2.5 py-1.5 text-left text-[var(--ds-fg-2)] [@media(hover:hover)]:hover:bg-[var(--ds-hover)] [@media(hover:hover)]:hover:text-[var(--ds-fg)] cursor-pointer"
            >
              <Sparkles className="h-3.5 w-3.5 shrink-0" />
              <span>{t('build.cleanRebuild')}</span>
            </button>
          )}

          {!isRunning && (
            <button
              type="button"
              role="menuitem"
              onClick={() => {
                setOpen(false);
                onAction('package');
              }}
              className="flex w-full items-center gap-2.5 rounded-sm px-2.5 py-1.5 text-left text-[var(--ds-fg-2)] [@media(hover:hover)]:hover:bg-[var(--ds-hover)] [@media(hover:hover)]:hover:text-[var(--ds-fg)] cursor-pointer"
            >
              <Package className="h-3.5 w-3.5 shrink-0" />
              <span>{packageLabel}</span>
            </button>
          )}
        </div>
      )}
    </div>
  );
}

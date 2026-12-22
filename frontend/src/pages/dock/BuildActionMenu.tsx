import React from 'react';
import { ChevronDown, Hammer, Package, Play, RefreshCw, Sparkles } from 'lucide-react';
import { type BuildAction, type Service } from '../../api';
import { menuClass, MenuDivider, MenuItem } from '../../components/Menu';
import { useI18n } from '../../i18n';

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

  const pick = (action: BuildAction) => () => {
    setOpen(false);
    onAction(action);
  };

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
        <div role="menu" className={`${menuClass} absolute right-0 z-40 mt-1.5 w-[248px]`}>
          <MenuItem
            icon={Play}
            hint={t('build.chainHint')}
            onClick={pick(isRunning ? 'build_and_restart' : 'build_and_start')}
          >
            {isRunning ? t('row.buildAndRestart') : t('row.buildAndStart')}
          </MenuItem>
          <MenuItem
            icon={RefreshCw}
            hint={refreshHint}
            onClick={pick(isRunning ? 'refresh_and_restart' : 'refresh_deps')}
          >
            {isRunning ? t('header.refreshAndRestart') : t('row.refreshDepsBuild')}
          </MenuItem>
          {!isRunning && (
            <>
              <MenuDivider />
              <MenuItem icon={Hammer} onClick={pick('prebuild')}>
                {t('build.onlyPrebuild')}
              </MenuItem>
              {isJava && (
                <MenuItem icon={Sparkles} onClick={pick('clean')}>
                  {t('build.cleanRebuild')}
                </MenuItem>
              )}
              <MenuItem icon={Package} onClick={pick('package')}>
                {packageLabel}
              </MenuItem>
            </>
          )}
        </div>
      )}
    </div>
  );
}

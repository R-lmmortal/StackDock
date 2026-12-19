import React from 'react';
import { getCurrentWindow } from '@tauri-apps/api/window';
import { Minus, Moon, PanelLeftOpen, RefreshCw, Square, Sun, X } from 'lucide-react';
import { isTauriRuntime } from '../api';
import { useI18n } from '../i18n';
import { formatShortcut, IS_MAC } from '../utils/platform';

interface TopBarProps {
  title: string;
  subtitle?: string;
  actions?: React.ReactNode;
  theme: 'dark' | 'light';
  refreshing: boolean;
  railCompact?: boolean;
  onToggleRail?: () => void;
  onToggleTheme: () => void;
  onRefresh: () => void;
}

function RestoreGlyph() {
  return (
    <svg width="11" height="11" viewBox="0 0 11 11" fill="none" aria-hidden="true">
      <path
        d="M3 1.5h6.5V8M1.5 3.5h6v6h-6v-6Z"
        stroke="currentColor"
        strokeWidth="1.2"
        strokeLinecap="round"
        strokeLinejoin="round"
      />
    </svg>
  );
}

export function TopBar({
  title,
  subtitle,
  actions,
  theme,
  refreshing,
  railCompact = false,
  onToggleRail,
  onToggleTheme,
  onRefresh,
}: TopBarProps) {
  const { t } = useI18n();
  const macDesktop = IS_MAC && isTauriRuntime();
  const [maximized, setMaximized] = React.useState(false);

  const syncMaximized = React.useCallback(async () => {
    if (!isTauriRuntime() || macDesktop) return;
    try {
      setMaximized(await getCurrentWindow().isMaximized());
    } catch {
      // ignore outside desktop window context
    }
  }, [macDesktop]);

  React.useEffect(() => {
    syncMaximized();
    window.addEventListener('resize', syncMaximized);
    return () => window.removeEventListener('resize', syncMaximized);
  }, [syncMaximized]);

  async function onMinimize() {
    if (isTauriRuntime()) await getCurrentWindow().minimize();
  }
  async function onToggleMax() {
    if (isTauriRuntime()) {
      await getCurrentWindow().toggleMaximize();
      await syncMaximized();
    }
  }
  async function onClose() {
    if (isTauriRuntime()) await getCurrentWindow().close();
  }

  return (
    <header
      data-tauri-drag-region
      className={`app-topbar flex shrink-0 items-center justify-between gap-3 bg-[var(--ds-shell)] select-none ${
        macDesktop ? 'h-12 pr-3 pl-2 max-md:pl-[88px]' : 'h-11 pr-2.5 pl-4 md:pl-2'
      }`}
    >
      <div data-tauri-drag-region className="flex min-w-0 items-center gap-2">
        {macDesktop && railCompact && onToggleRail && (
          <button
            type="button"
            onClick={onToggleRail}
            title={t('nav.expand')}
            aria-label={t('nav.expand')}
            className="hidden h-7 w-7 shrink-0 items-center justify-center rounded-sm text-[var(--ds-fg-2)] [@media(hover:hover)]:hover:bg-[var(--ds-hover)] [@media(hover:hover)]:hover:text-[var(--ds-fg)] active:scale-95 transition-[transform,background-color,color] duration-150 cursor-pointer md:flex"
          >
            <PanelLeftOpen className="h-[15px] w-[15px]" />
          </button>
        )}
        <div data-tauri-drag-region className="flex min-w-0 items-baseline gap-2.5">
          <h1
            data-tauri-drag-region
            className="truncate text-sm font-semibold tracking-[-0.01em] text-[var(--ds-fg)]"
          >
            {title}
          </h1>
          {subtitle && (
            <span
              data-tauri-drag-region
              className="hidden truncate text-xs text-[var(--ds-fg-3)] min-[990px]:inline"
            >
              {subtitle}
            </span>
          )}
        </div>
      </div>

      <div className="flex shrink-0 items-center gap-1.5">
        {actions && <div className="flex items-center gap-1.5">{actions}</div>}
        {actions && <span className="mx-1 h-3.5 w-px bg-[var(--ds-hairline-strong)]" />}

        <button
          type="button"
          onClick={onRefresh}
          disabled={refreshing}
          title={t('topbar.refreshTitle', { shortcut: formatShortcut('R') })}
          aria-label={t('topbar.refreshAria')}
          className="flex h-7 w-7 items-center justify-center rounded-sm text-[var(--ds-fg-2)] [@media(hover:hover)]:hover:bg-[var(--ds-hover)] [@media(hover:hover)]:hover:text-[var(--ds-fg)] active:scale-95 transition-[transform,background-color,color] duration-150 cursor-pointer"
        >
          <RefreshCw className={`h-3.5 w-3.5 ${refreshing ? 'animate-spin' : ''}`} />
        </button>

        <button
          type="button"
          onClick={onToggleTheme}
          title={theme === 'dark' ? t('topbar.switchToLight') : t('topbar.switchToDark')}
          aria-label={t('topbar.toggleThemeAria')}
          className="flex h-7 w-7 items-center justify-center rounded-sm text-[var(--ds-fg-2)] [@media(hover:hover)]:hover:bg-[var(--ds-hover)] [@media(hover:hover)]:hover:text-[var(--ds-fg)] active:scale-95 transition-[transform,background-color,color] duration-150 cursor-pointer"
        >
          {theme === 'dark' ? <Sun className="h-3.5 w-3.5" /> : <Moon className="h-3.5 w-3.5" />}
        </button>

        {!macDesktop && (
          <>
            <span className="mx-1 hidden h-3.5 w-px bg-[var(--ds-hairline-strong)] min-[990px]:inline-block" />

            <div className="hidden items-center gap-0.5 sm:flex">
              <button
                type="button"
                onClick={onMinimize}
                title={t('topbar.minimize')}
                aria-label={t('topbar.minimize')}
                className="flex h-7 w-8 items-center justify-center rounded-sm text-[var(--ds-fg-2)] [@media(hover:hover)]:hover:bg-[var(--ds-hover)] [@media(hover:hover)]:hover:text-[var(--ds-fg)] active:scale-95 transition-[transform,background-color,color] duration-150 cursor-pointer"
              >
                <Minus className="h-3.5 w-3.5" />
              </button>
              <button
                type="button"
                onClick={onToggleMax}
                title={maximized ? t('topbar.restore') : t('topbar.maximize')}
                aria-label={maximized ? t('topbar.restore') : t('topbar.maximize')}
                className="flex h-7 w-8 items-center justify-center rounded-sm text-[var(--ds-fg-2)] [@media(hover:hover)]:hover:bg-[var(--ds-hover)] [@media(hover:hover)]:hover:text-[var(--ds-fg)] active:scale-95 transition-[transform,background-color,color] duration-150 cursor-pointer"
              >
                {maximized ? <RestoreGlyph /> : <Square className="h-[11px] w-[11px]" />}
              </button>
              <button
                type="button"
                onClick={onClose}
                title={t('topbar.closeWindow')}
                aria-label={t('topbar.closeWindow')}
                className="flex h-7 w-8 items-center justify-center rounded-sm text-[var(--ds-fg-2)] [@media(hover:hover)]:hover:bg-[#ff3b30] [@media(hover:hover)]:hover:text-white active:scale-95 transition-[transform,background-color,color] duration-150 cursor-pointer"
              >
                <X className="h-3.5 w-3.5" />
              </button>
            </div>
          </>
        )}
      </div>
    </header>
  );
}

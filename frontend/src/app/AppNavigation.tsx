/** Desktop sidebar (brand, tabs, status card) and the compact bottom tab bar under 768px. */
import { ChevronRight, Square } from 'lucide-react';
import { NavigationRail } from '../components/NavigationRail';
import { StatusDot, useConfirmClick } from '../components/UiPrimitives';
import { useI18n } from '../i18n';
import { formatShortcut } from '../utils/platform';
import { BrandGlyph, NAV_ITEMS, type TabKey } from './navigation';

interface SidebarStatus {
  runningCount: number;
  abnormalCount: number;
  totalMemoryMb: number;
  version: string;
  onShowAbnormal: () => void;
  onStopAll: () => void;
}

/** Memory use and problems at a glance. A narrow rail only has room for the stop button. */
function StatusCard({
  runningCount,
  abnormalCount,
  totalMemoryMb,
  version,
  onShowAbnormal,
  onStopAll,
}: SidebarStatus) {
  const { t } = useI18n();
  const { armed, click, disarm } = useConfirmClick(onStopAll);
  const stopLabel = armed
    ? t('sidebar.confirmStopAll', { count: runningCount })
    : t('sidebar.stopAll');
  const memory = totalMemoryMb >= 100 ? Math.round(totalMemoryMb) : totalMemoryMb.toFixed(1);
  const stopTone = armed
    ? 'bg-[var(--ds-danger-soft)] text-[var(--ds-danger-text)]'
    : 'text-[var(--ds-fg-2)] [@media(hover:hover)]:hover:bg-[var(--ds-danger-soft)] [@media(hover:hover)]:hover:text-[var(--ds-danger-text)]';
  return (
    <>
      <div className="rail-status-footer p-2.5">
        <div className="shadow-[var(--ds-card-shadow)] rounded-lg bg-[var(--ds-card-bg)] px-3 py-2.5 ring-1 ring-inset ring-[var(--ds-hairline)]">
          <div className="flex items-baseline justify-between gap-2">
            <span className="text-2xs text-[var(--ds-fg-3)]">{t('sidebar.memory')}</span>
            <span className="tabular-nums font-mono-code text-2xs text-[var(--ds-fg-3)]">
              v{version}
            </span>
          </div>
          <div className="mt-0.5 tabular-nums text-base font-semibold tracking-[-0.01em] text-[var(--ds-fg)]">
            {totalMemoryMb > 0 ? `${memory} MB` : '—'}
          </div>
          {abnormalCount > 0 ? (
            <button
              type="button"
              onClick={onShowAbnormal}
              className="-mx-1.5 mt-1 flex w-[calc(100%+12px)] items-center gap-2 rounded-sm px-1.5 py-1 text-xs font-medium text-[var(--ds-danger-text)] [@media(hover:hover)]:hover:bg-[var(--ds-danger-soft)] cursor-pointer"
            >
              <StatusDot tone="danger" />
              <span className="truncate">{t('sidebar.abnormal', { count: abnormalCount })}</span>
              <ChevronRight className="ml-auto h-3 w-3 shrink-0" />
            </button>
          ) : (
            <div className="mt-1 flex items-center gap-2 py-1 text-xs text-[var(--ds-fg-2)]">
              <StatusDot tone={runningCount > 0 ? 'ok' : 'muted'} />
              <span className="truncate">
                {runningCount > 0 ? t('sidebar.healthy') : t('sidebar.idle')}
              </span>
            </div>
          )}
          {runningCount > 0 && (
            <button
              type="button"
              onClick={click}
              onBlur={disarm}
              className={`mt-1.5 flex h-7 w-full items-center justify-center gap-1.5 rounded-sm text-xs font-medium ring-1 ring-inset ring-[var(--ds-hairline)] transition-colors duration-150 cursor-pointer ${stopTone}`}
            >
              <Square className="h-2.5 w-2.5 shrink-0 fill-current" />
              <span className="truncate">{stopLabel}</span>
            </button>
          )}
        </div>
      </div>
      {runningCount > 0 && (
        <button
          type="button"
          onClick={click}
          onBlur={disarm}
          title={stopLabel}
          aria-label={stopLabel}
          className={`rail-compact-stop mx-2 mb-2.5 h-10 flex-col items-center justify-center gap-1 rounded-md text-2xs font-medium transition-colors duration-150 cursor-pointer ${stopTone}`}
        >
          <Square className="h-3 w-3 fill-current" />
          {armed && <span>{t('common.confirm')}</span>}
        </button>
      )}
    </>
  );
}

export function AppSidebar({
  compact,
  onToggleCompact,
  tab,
  onSelectTab,
  status,
}: {
  compact: boolean;
  onToggleCompact: () => void;
  tab: TabKey;
  onSelectTab: (next: TabKey) => void;
  status: SidebarStatus;
}) {
  const { t } = useI18n();
  const { runningCount } = status;
  return (
    <NavigationRail compact={compact} onToggleCompact={onToggleCompact}>
      <div
        data-tauri-drag-region
        className="rail-brand flex h-11 shrink-0 items-center gap-2.5 px-3.5"
      >
        <BrandGlyph />
        <div data-tauri-drag-region className="min-w-0">
          <div
            data-tauri-drag-region
            className="truncate text-sm font-semibold tracking-[-0.01em] leading-tight text-[var(--ds-fg)]"
          >
            StackDock
          </div>
        </div>
      </div>

      <nav aria-label={t('nav.primary')} className="flex-1 space-y-1 px-2.5 pt-1.5">
        {NAV_ITEMS.map((item) => {
          const Icon = item.icon;
          const active = tab === item.key;
          const label = t(item.labelKey);
          const showLivePill = item.key === 'dock' && runningCount > 0;
          return (
            <button
              key={item.key}
              aria-current={active ? 'page' : undefined}
              type="button"
              title={`${label} (${formatShortcut(item.shortcut)})`}
              onClick={() => onSelectTab(item.key)}
              style={active ? { boxShadow: 'var(--ds-nav-active-shadow)' } : undefined}
              className={`group flex h-[34px] w-full items-center justify-between rounded-md px-2.5 text-sm font-medium active:scale-[0.98] transition-[transform,background-color,color] duration-150 cursor-pointer ${
                active
                  ? 'app-nav-active bg-[var(--ds-nav-active)] text-[var(--ds-fg)]'
                  : 'text-[var(--ds-fg-2)] [@media(hover:hover)]:hover:bg-[var(--ds-hover)] [@media(hover:hover)]:hover:text-[var(--ds-fg)]'
              }`}
            >
              <span className="flex min-w-0 items-center gap-2.5">
                <Icon
                  className={`h-[15px] w-[15px] shrink-0 transition-opacity duration-150 ${
                    active
                      ? 'text-[var(--ds-accent-text)] opacity-100'
                      : 'opacity-72 group-hover:opacity-100'
                  }`}
                />
                <span className="truncate">{label}</span>
              </span>

              {showLivePill && (
                <span className="nav-live-pill inline-flex h-[18px] min-w-[20px] items-center justify-center rounded-full bg-[var(--ds-ok-soft)] px-1.5 tabular-nums font-mono-code text-2xs font-semibold text-[var(--ds-ok-text)]">
                  {runningCount}
                </span>
              )}
            </button>
          );
        })}
      </nav>

      <StatusCard {...status} />
    </NavigationRail>
  );
}

export function MobileNav({
  tab,
  onSelectTab,
}: {
  tab: TabKey;
  onSelectTab: (next: TabKey) => void;
}) {
  const { t } = useI18n();
  return (
    <nav
      aria-label={t('nav.mobile')}
      className="grid h-13 shrink-0 grid-cols-5 gap-1 border-t border-[var(--ds-hairline)] bg-[var(--ds-shell)] px-2 py-1.5 md:hidden"
    >
      {NAV_ITEMS.map((item) => {
        const Icon = item.icon;
        const active = tab === item.key;
        return (
          <button
            key={item.key}
            type="button"
            onClick={() => onSelectTab(item.key)}
            style={active ? { boxShadow: 'var(--ds-nav-active-shadow)' } : undefined}
            className={`flex flex-col items-center justify-center gap-0.5 rounded-md text-2xs font-medium active:scale-95 transition-[transform,background-color,color] duration-150 cursor-pointer ${
              active ? 'bg-[var(--ds-nav-active)] text-[var(--ds-fg)]' : 'text-[var(--ds-fg-3)]'
            }`}
          >
            <Icon className="h-4 w-4" />
            <span>{t(item.shortLabelKey)}</span>
          </button>
        );
      })}
    </nav>
  );
}

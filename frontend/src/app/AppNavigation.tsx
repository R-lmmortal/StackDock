/** Desktop sidebar (brand, tabs, status footer) and the compact bottom tab bar under 768px. */
import { NavigationRail } from '../components/NavigationRail';
import { StatusDot } from '../components/UiPrimitives';
import { useI18n } from '../i18n';
import { formatShortcut } from '../utils/platform';
import { BrandGlyph, NAV_ITEMS, type TabKey } from './navigation';

export function AppSidebar({
  compact,
  onToggleCompact,
  tab,
  onSelectTab,
  runningCount,
  totalMemoryMb,
  serviceCount,
  jdkCount,
  version,
}: {
  compact: boolean;
  onToggleCompact: () => void;
  tab: TabKey;
  onSelectTab: (next: TabKey) => void;
  runningCount: number;
  totalMemoryMb: number;
  serviceCount: number;
  jdkCount: number;
  version: string;
}) {
  const { t } = useI18n();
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

      {/* Quiet sidebar status footer */}
      <div className="rail-status-footer p-2.5">
        <div className="shadow-[var(--ds-card-shadow)] rounded-lg bg-[var(--ds-card-bg)] px-3 py-2.5 ring-1 ring-inset ring-[var(--ds-hairline)]">
          <div className="flex items-center justify-between gap-2">
            <span className="flex items-center gap-2 whitespace-nowrap text-xs font-medium text-[var(--ds-fg)]">
              <StatusDot tone={runningCount > 0 ? 'ok' : 'muted'} pulse={runningCount > 0} />
              {runningCount > 0
                ? t('sidebar.runningCount', { count: runningCount })
                : t('sidebar.engineReady')}
            </span>
            <span className="tabular-nums font-mono-code text-2xs text-[var(--ds-fg-3)]">
              v{version}
            </span>
          </div>
          <div className="mt-1.5 flex items-center justify-between text-2xs text-[var(--ds-fg-3)]">
            <span className="tabular-nums font-mono-code">
              {totalMemoryMb > 0
                ? `${totalMemoryMb >= 100 ? Math.round(totalMemoryMb) : totalMemoryMb.toFixed(1)} MB`
                : t('sidebar.servicesCount', { count: serviceCount })}
            </span>
            <span className="tabular-nums font-mono-code">{jdkCount} JDK</span>
          </div>
        </div>
      </div>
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

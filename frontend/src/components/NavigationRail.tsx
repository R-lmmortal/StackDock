import './navigation.css';
import React from 'react';
import { PanelLeftClose, PanelLeftOpen } from 'lucide-react';
import { isTauriRuntime } from '../api';
import { useI18n } from '../i18n';
import { IS_MAC } from '../utils/platform';

const COMPACT_MEDIA = '(max-width: 980px)';
const STORAGE_KEY = 'ds-rail-compact';

export function useRailCompact() {
  const [compact, setCompactState] = React.useState<boolean>(() => {
    if (typeof window === 'undefined') return false;
    if (window.matchMedia(COMPACT_MEDIA).matches) return true;
    try {
      const saved = window.localStorage.getItem(STORAGE_KEY);
      if (saved === 'true') return true;
      if (saved === 'false') return false;
    } catch {
      // ignore storage errors
    }
    return false;
  });

  React.useEffect(() => {
    const media = window.matchMedia(COMPACT_MEDIA);
    const onChange = () => {
      if (media.matches) {
        setCompactState(true);
      } else {
        try {
          const saved = window.localStorage.getItem(STORAGE_KEY);
          setCompactState(saved === 'true');
        } catch {
          setCompactState(false);
        }
      }
    };
    media.addEventListener('change', onChange);
    return () => media.removeEventListener('change', onChange);
  }, []);

  const toggleCompact = React.useCallback(() => {
    setCompactState((prev) => {
      const next = !prev;
      try {
        window.localStorage.setItem(STORAGE_KEY, String(next));
      } catch {
        // ignore storage errors
      }
      return next;
    });
  }, []);

  return { compact, toggleCompact };
}

export function NavigationRail({
  compact,
  onToggleCompact,
  children,
}: {
  compact: boolean;
  onToggleCompact: () => void;
  children: React.ReactNode;
}) {
  const { t } = useI18n();
  const macDesktop = IS_MAC && isTauriRuntime();
  const Toggle = compact ? PanelLeftOpen : PanelLeftClose;
  const label = compact ? t('nav.expand') : t('nav.collapse');
  return (
    <aside
      className="navigation-rail hidden shrink-0 flex-col md:flex"
      data-compact={compact}
      data-macos={macDesktop ? 'true' : undefined}
    >
      {macDesktop && (
        <header className="rail-macos-inset" data-tauri-drag-region>
          {!compact && (
            <button
              type="button"
              aria-label={label}
              aria-expanded={!compact}
              title={label}
              onClick={onToggleCompact}
              className="rail-macos-toggle"
            >
              <PanelLeftClose size={15} />
            </button>
          )}
        </header>
      )}
      {children}
      {!macDesktop && (
        <button
          type="button"
          aria-label={label}
          aria-expanded={!compact}
          title={label}
          className="rail-toggle"
          onClick={onToggleCompact}
        >
          <Toggle size={16} />
          {!compact && <span>{label}</span>}
        </button>
      )}
    </aside>
  );
}

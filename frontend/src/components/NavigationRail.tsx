import './navigation.css';
import React from 'react';
import { PanelLeftClose, PanelLeftOpen } from 'lucide-react';
import { isTauriRuntime } from '../api';
import { useI18n } from '../i18n';
import { IS_MAC } from '../utils/platform';

const COMPACT = '(max-width: 1199px)';

export function NavigationRail({ children }: { children: React.ReactNode }) {
  const { t } = useI18n();
  const macDesktop = IS_MAC && isTauriRuntime();
  const [compact, setCompact] = React.useState(() => matchMedia(COMPACT).matches);
  React.useEffect(() => {
    const media = matchMedia(COMPACT);
    const resize = () => setCompact(media.matches);
    media.addEventListener('change', resize);
    return () => media.removeEventListener('change', resize);
  }, []);
  const Toggle = compact ? PanelLeftOpen : PanelLeftClose;
  const label = compact ? t('nav.expand') : t('nav.collapse');
  return (
    <aside
      className="navigation-rail hidden shrink-0 flex-col md:flex"
      data-compact={compact}
      data-macos={macDesktop ? 'true' : undefined}
    >
      {macDesktop && <header className="rail-macos-inset" data-tauri-drag-region />}
      {children}
      <button
        type="button"
        aria-label={label}
        aria-expanded={!compact}
        title={label}
        className="rail-toggle"
        onClick={() => setCompact((value) => !value)}
      >
        <Toggle size={16} />
        {!compact && <span>{label}</span>}
      </button>
    </aside>
  );
}

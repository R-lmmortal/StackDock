/** Label and colour helpers for the service overview tab. */
import { t, type Locale } from '../../i18n';

export function formatRelativeTime(iso: string | null | undefined): string {
  if (!iso) return '—';
  const ts = Date.parse(iso);
  if (Number.isNaN(ts)) return '—';
  const diffSec = Math.max(0, Math.floor((Date.now() - ts) / 1000));
  if (diffSec < 10) return t('time.justNow');
  if (diffSec < 60) return t('time.secondsAgo', { n: diffSec });
  const min = Math.floor(diffSec / 60);
  if (min < 60) return t('time.minutesAgo', { n: min });
  const hr = Math.floor(min / 60);
  if (hr < 24) return t('time.hoursAgo', { n: hr });
  return t('time.daysAgo', { n: Math.floor(hr / 24) });
}

export function shortenArchitectureLabel(pattern: string): string {
  return pattern
    .replace('多模块分层架构', '分层架构')
    .replace('多模块后端架构', '多模块')
    .replace('前端工程', '前端')
    .replace('Multi-Module Layered', 'Layered')
    .replace('Multi-Module Backend', 'Multi-Module')
    .replace('Multi-Module Architecture', 'Layered')
    .replace('Single-Module Service', 'Single-Module');
}

export function shortenBuildToolLabel(label: string, locale: Locale): string {
  if (locale === 'en') {
    return label
      .replace('Multi-Project (Wrapper)', 'Multi-Module · Wrapper')
      .replace('Multi-Module (Wrapper)', 'Multi-Module · Wrapper');
  }
  return label
    .replace('Multi-Project (Wrapper)', '多模块 · Wrapper')
    .replace('Multi-Module (Wrapper)', '多模块 · Wrapper')
    .replace('Multi-Project', '多模块')
    .replace('Multi-Module', '多模块');
}

export function roleTone(role: string, isCurrent: boolean): { dot: string; border: string } {
  if (isCurrent) {
    return {
      dot: 'bg-[var(--ds-accent)]',
      border: 'border-[var(--ds-accent)]/55 bg-[var(--ds-surface-raised)]',
    };
  }
  switch (role) {
    case 'frontend':
      return {
        dot: 'bg-[var(--ds-ok)]',
        border: 'border-[var(--ds-hairline-strong)] bg-[var(--ds-canvas)]',
      };
    case 'entry':
      return {
        dot: 'bg-[var(--ds-accent)]',
        border: 'border-[var(--ds-hairline-strong)] bg-[var(--ds-canvas)]',
      };
    case 'domain':
    case 'infrastructure':
      return {
        dot: 'bg-[var(--ds-warn)]',
        border: 'border-[var(--ds-hairline-strong)] bg-[var(--ds-canvas)]',
      };
    default:
      return {
        dot: 'bg-[var(--ds-fg-3)]',
        border: 'border-[var(--ds-hairline-strong)] bg-[var(--ds-canvas)]',
      };
  }
}

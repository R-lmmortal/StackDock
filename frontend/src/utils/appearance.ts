import type { Settings } from '../api';

export type Appearance = Pick<Settings, 'ui_font' | 'code_font' | 'ui_font_size' | 'log_font_size'>;

export const UI_FONT_SIZES = [12, 13, 14, 15, 16];
export const LOG_FONT_SIZES = [11, 12, 13, 14, 16, 18];

/** The size the type scale in index.css is designed around. */
const BASE_UI_FONT_SIZE = 13;
const STORAGE_KEY = 'ds-appearance';

export const DEFAULT_APPEARANCE: Appearance = {
  ui_font: '',
  code_font: '',
  ui_font_size: BASE_UI_FONT_SIZE,
  log_font_size: 12,
};

/** Quote a family name for CSS, or return '' for the bundled default. */
export function cssFontFamily(name: string): string {
  return name ? `"${name.replace(/["\\]/g, '')}"` : '';
}

/** Chosen fonts go in front of the bundled stacks, so missing glyphs still fall back. */
export function applyAppearance(appearance: Appearance) {
  const root = document.documentElement.style;
  const setOrClear = (name: string, value: string) =>
    value ? root.setProperty(name, value) : root.removeProperty(name);
  const ui = cssFontFamily(appearance.ui_font);
  const code = cssFontFamily(appearance.code_font);
  setOrClear('--ds-font-ui', ui && `${ui}, var(--ds-font-ui-default)`);
  setOrClear('--ds-font-code', code && `${code}, var(--ds-font-code-default)`);
  root.setProperty('--ds-ui-scale', String(appearance.ui_font_size / BASE_UI_FONT_SIZE));
  root.setProperty('--ds-log-size', `${appearance.log_font_size}px`);
  try {
    window.localStorage.setItem(STORAGE_KEY, JSON.stringify(appearance));
  } catch {
    // The cache only avoids a flash of default fonts at startup.
  }
}

/** Apply the last known appearance before the first paint; the database stays authoritative. */
export function applyCachedAppearance() {
  try {
    const cached = window.localStorage.getItem(STORAGE_KEY);
    if (cached) applyAppearance({ ...DEFAULT_APPEARANCE, ...JSON.parse(cached) });
  } catch {
    // Fall back to the defaults in index.css.
  }
}

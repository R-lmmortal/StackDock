/** The saved theme choice and the light or dark theme it currently resolves to. */
import React from 'react';
import type { Settings } from '../api';
import { readStored, writeStored } from '../utils/storage';

export type ThemeSetting = 'dark' | 'light' | 'auto';

export function normalizeThemeSetting(value: string | null | undefined): ThemeSetting {
  return value === 'light' || value === 'auto' ? value : 'dark';
}

function useSystemLight() {
  const [systemLight, setSystemLight] = React.useState(
    () => window.matchMedia('(prefers-color-scheme: light)').matches,
  );

  React.useEffect(() => {
    const media = window.matchMedia('(prefers-color-scheme: light)');
    const update = () => setSystemLight(media.matches);
    update();
    media.addEventListener('change', update);
    return () => media.removeEventListener('change', update);
  }, []);
  return systemLight;
}

/** Puts the console settings on the root element, where the stylesheet reads them. */
export function useConsoleTheme(settings: Settings | null) {
  const systemLight = useSystemLight();
  React.useLayoutEffect(() => {
    if (!settings) return;
    const root = document.documentElement.dataset;
    const { log_theme: theme } = settings;
    root.logTheme = theme === 'auto' ? (systemLight ? 'light' : 'dark') : theme;
    root.nativeConsole = String(settings.native_console);
    root.logTimestamps = String(settings.log_timestamps);
  }, [settings, systemLight]);
}

export function useTheme() {
  const [setting, setSetting] = React.useState(() => normalizeThemeSetting(readStored('ds-theme')));
  const systemLight = useSystemLight();
  const theme = setting === 'auto' ? (systemLight ? 'light' : 'dark') : setting;
  React.useLayoutEffect(() => {
    const html = document.documentElement;
    html.classList.remove('dark', 'light');
    html.classList.add(theme);
  }, [theme]);
  React.useEffect(() => writeStored('ds-theme', setting), [setting]);

  return { themeSetting: setting, setThemeSetting: setSetting };
}

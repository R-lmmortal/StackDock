/** The saved theme choice and the light or dark theme it currently resolves to. */
import React from 'react';
import { readStored, writeStored } from '../utils/storage';

export type ThemeSetting = 'dark' | 'light' | 'auto';

export function normalizeThemeSetting(value: string | null | undefined): ThemeSetting {
  return value === 'light' || value === 'auto' ? value : 'dark';
}

export function useTheme() {
  const [setting, setSetting] = React.useState(() => normalizeThemeSetting(readStored('ds-theme')));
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

  const theme = setting === 'auto' ? (systemLight ? 'light' : 'dark') : setting;
  React.useLayoutEffect(() => {
    const html = document.documentElement;
    html.classList.remove('dark', 'light');
    html.classList.add(theme);
  }, [theme]);
  React.useEffect(() => writeStored('ds-theme', setting), [setting]);

  return { themeSetting: setting, setThemeSetting: setSetting };
}

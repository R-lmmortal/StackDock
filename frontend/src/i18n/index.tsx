import React from 'react';
import {
  getCurrentLocale,
  getLocaleSetting,
  setLocaleSetting,
  subscribeLocale,
  translate,
  type Locale,
  type LocaleSetting,
  type MessageKey,
} from './core';

interface I18nContextValue {
  locale: Locale;
  localeSetting: LocaleSetting;
  setLocaleSetting: (next: LocaleSetting) => Locale;
  t: (key: MessageKey, params?: Record<string, string | number>) => string;
}

const I18nContext = React.createContext<I18nContextValue | null>(null);

export function I18nProvider({ children }: { children: React.ReactNode }) {
  const locale = React.useSyncExternalStore(subscribeLocale, getCurrentLocale, getCurrentLocale);
  const localeSetting = React.useSyncExternalStore(
    subscribeLocale,
    getLocaleSetting,
    getLocaleSetting,
  );

  const value = React.useMemo<I18nContextValue>(
    () => ({
      locale,
      localeSetting,
      setLocaleSetting,
      t: (key, params) => translate(locale, key, params),
    }),
    [locale, localeSetting],
  );

  return <I18nContext.Provider value={value}>{children}</I18nContext.Provider>;
}

export function useI18n(): I18nContextValue {
  const ctx = React.useContext(I18nContext);
  if (ctx) return ctx;
  const locale = getCurrentLocale();
  return {
    locale,
    localeSetting: getLocaleSetting(),
    setLocaleSetting,
    t: (key, params) => translate(locale, key, params),
  };
}

export {
  applyCachedLocale,
  formatLocaleClock,
  getCurrentLocale,
  getLocaleSetting,
  normalizeLocaleSetting,
  resolveLocale,
  setLocaleSetting,
  t,
  translate,
  type Locale,
  type LocaleSetting,
  type MessageKey,
} from './core';

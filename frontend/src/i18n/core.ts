import { zhCN, type MessageKey } from './zh-CN.ts';
import { en } from './en.ts';

export type Locale = 'zh-CN' | 'en';
export type LocaleSetting = 'auto' | Locale;
export type { MessageKey };

const STORAGE_KEY = 'ds-locale';

const DICTIONARIES: Record<Locale, Record<MessageKey, string>> = {
  'zh-CN': zhCN,
  en,
};

export function normalizeLocaleSetting(raw: string | null | undefined): LocaleSetting {
  const val = (raw ?? '').trim().toLowerCase();
  if (val === 'en' || val.startsWith('en-') || val.startsWith('en_')) return 'en';
  if (val === 'zh' || val.startsWith('zh-') || val.startsWith('zh_')) return 'zh-CN';
  return 'auto';
}

export function detectBrowserLocale(navigatorLang?: string): Locale {
  const raw =
    navigatorLang ??
    (typeof navigator !== 'undefined' ? navigator.language || navigator.languages?.[0] : '');
  const lower = (raw ?? '').trim().toLowerCase();
  if (!lower) return 'zh-CN';
  return lower.startsWith('zh') ? 'zh-CN' : 'en';
}

export function resolveLocale(
  setting: string | null | undefined,
  navigatorLang?: string,
): Locale {
  const normalized = normalizeLocaleSetting(setting);
  if (normalized === 'en') return 'en';
  if (normalized === 'zh-CN') return 'zh-CN';
  return detectBrowserLocale(navigatorLang);
}

function readCachedLocaleSetting(): LocaleSetting {
  if (typeof window === 'undefined') return 'auto';
  try {
    return normalizeLocaleSetting(window.localStorage.getItem(STORAGE_KEY));
  } catch {
    return 'auto';
  }
}

let currentSetting: LocaleSetting = readCachedLocaleSetting();
let currentLocale: Locale = resolveLocale(currentSetting);
const listeners = new Set<() => void>();

function syncDocumentLang(locale: Locale) {
  if (typeof document !== 'undefined') {
    document.documentElement.lang = locale;
  }
}

export function applyCachedLocale(): Locale {
  currentSetting = readCachedLocaleSetting();
  currentLocale = resolveLocale(currentSetting);
  syncDocumentLang(currentLocale);
  return currentLocale;
}

export function getLocaleSetting(): LocaleSetting {
  return currentSetting;
}

export function getCurrentLocale(): Locale {
  return currentLocale;
}

export function setLocaleSetting(next: LocaleSetting): Locale {
  const normalized = normalizeLocaleSetting(next);
  const resolved = resolveLocale(normalized);
  const changed = normalized !== currentSetting || resolved !== currentLocale;
  currentSetting = normalized;
  currentLocale = resolved;
  syncDocumentLang(resolved);
  if (typeof window !== 'undefined') {
    try {
      window.localStorage.setItem(STORAGE_KEY, normalized);
    } catch {
      // ignore storage errors
    }
  }
  if (changed) {
    listeners.forEach((fn) => fn());
  }
  return resolved;
}

export function subscribeLocale(listener: () => void): () => void {
  listeners.add(listener);
  return () => listeners.delete(listener);
}

export function translate(
  locale: Locale,
  key: MessageKey,
  params?: Record<string, string | number>,
): string {
  const template = DICTIONARIES[locale][key] ?? zhCN[key] ?? key;
  if (!params) return template;
  return template.replace(/\{(\w+)\}/g, (_, k: string) =>
    params[k] !== undefined ? String(params[k]) : `{${k}}`,
  );
}

export function t(key: MessageKey, params?: Record<string, string | number>): string {
  return translate(currentLocale, key, params);
}

export function formatLocaleClock(iso: string | Date): string {
  try {
    const date = typeof iso === 'string' ? new Date(iso) : iso;
    return date.toLocaleTimeString(currentLocale === 'en' ? 'en-US' : 'zh-CN', {
      hour12: false,
    });
  } catch {
    return typeof iso === 'string' ? iso : '';
  }
}

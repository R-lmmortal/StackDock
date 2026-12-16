import type { Service } from '../api';
import { getCurrentLocale } from '../i18n';

export interface Fixture {
  sid: string;
  svc?: Service;
  now: string;
  buildTool: string;
}

export function previewBi(zh: string, en: string): string {
  return getCurrentLocale() === 'en' ? en : zh;
}

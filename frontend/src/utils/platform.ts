type PlatformNavigator = {
  userAgentData?: { platform?: string };
  platform?: string;
  userAgent?: string;
};

export function isMacOS(nav?: PlatformNavigator): boolean {
  const target =
    nav ?? (typeof navigator !== 'undefined' ? (navigator as PlatformNavigator) : undefined);
  if (!target) return false;
  const platform = target.userAgentData?.platform || target.platform || target.userAgent || '';
  return /mac/i.test(platform);
}

export const IS_MAC = isMacOS();
export const MOD_KEY = IS_MAC ? '⌘' : 'Ctrl';

export function formatShortcut(key: string, mac = IS_MAC): string {
  return mac ? `⌘${key}` : `Ctrl+${key}`;
}

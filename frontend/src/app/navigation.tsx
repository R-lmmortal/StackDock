/** Top-level tabs, their shortcuts and the values cached in localStorage between launches. */
import React from 'react';
import { Cpu, LayoutGrid, Radio, SlidersHorizontal, Terminal } from 'lucide-react';
import { type MessageKey } from '../i18n';
import { readStored } from '../utils/storage';

export type TabKey = 'dock' | 'overview' | 'ports' | 'toolchains' | 'settings';

export const NAV_ITEMS: Array<{
  key: TabKey;
  labelKey: MessageKey;
  shortLabelKey: MessageKey;
  shortcut: string;
  subtitleKey: MessageKey;
  icon: React.ComponentType<{ className?: string }>;
}> = [
  {
    key: 'dock',
    labelKey: 'nav.dock',
    shortLabelKey: 'nav.dockShort',
    shortcut: '1',
    subtitleKey: 'nav.dockSubtitle',
    icon: Terminal,
  },
  {
    key: 'overview',
    labelKey: 'nav.overview',
    shortLabelKey: 'nav.overviewShort',
    shortcut: '2',
    subtitleKey: 'nav.overviewSubtitle',
    icon: LayoutGrid,
  },
  {
    key: 'ports',
    labelKey: 'nav.ports',
    shortLabelKey: 'nav.portsShort',
    shortcut: '3',
    subtitleKey: 'nav.portsSubtitle',
    icon: Radio,
  },
  {
    key: 'toolchains',
    labelKey: 'nav.toolchains',
    shortLabelKey: 'nav.toolchainsShort',
    shortcut: '4',
    subtitleKey: 'nav.toolchainsSubtitle',
    icon: Cpu,
  },
  {
    key: 'settings',
    labelKey: 'nav.settings',
    shortLabelKey: 'nav.settingsShort',
    shortcut: '5',
    subtitleKey: 'nav.settingsSubtitle',
    icon: SlidersHorizontal,
  },
];

export function readCachedTab(): TabKey {
  const cached = readStored('ds-active-tab');
  return NAV_ITEMS.find((item) => item.key === cached)?.key ?? 'dock';
}

export function readCachedSelectedService(): string | null {
  return readStored('ds-selected-service') || null;
}

export function BrandGlyph() {
  return (
    <img
      src="/icon.png"
      alt="StackDock"
      width={26}
      height={26}
      draggable={false}
      data-tauri-drag-region
      className="h-[26px] w-[26px] shrink-0 select-none"
    />
  );
}

/** Global Ctrl/⌘ shortcuts: 1–5 switch tabs, K search, `,` settings, R refresh, O import, B navigation. */
import React from 'react';
import { NAV_ITEMS, type TabKey } from './navigation';

interface ShortcutActions {
  setTab: (next: TabKey) => void;
  setPanel: (panel: 'search') => void;
  fetchAll: () => unknown;
  openImportDrawer: (projectId: null) => void;
  toggleRail: () => void;
}

export function useGlobalShortcuts({
  setTab,
  setPanel,
  fetchAll,
  openImportDrawer,
  toggleRail,
}: ShortcutActions) {
  React.useEffect(() => {
    const onKeyDown = (e: KeyboardEvent) => {
      if (!e.ctrlKey && !e.metaKey) return;
      if (e.shiftKey || e.altKey) return;

      const idx = ['1', '2', '3', '4', '5'].indexOf(e.key);
      if (idx >= 0 && NAV_ITEMS[idx]) {
        e.preventDefault();
        setTab(NAV_ITEMS[idx].key);
        return;
      }
      if (e.key.toLowerCase() === 'k') {
        e.preventDefault();
        setPanel('search');
        return;
      }
      if (e.key === ',') {
        e.preventDefault();
        setTab('settings');
        return;
      }
      if (e.key.toLowerCase() === 'r') {
        e.preventDefault();
        fetchAll();
        return;
      }
      if (e.key.toLowerCase() === 'o') {
        e.preventDefault();
        openImportDrawer(null);
        return;
      }
      if (e.key.toLowerCase() === 'b') {
        e.preventDefault();
        toggleRail();
      }
    };
    window.addEventListener('keydown', onKeyDown);
    return () => window.removeEventListener('keydown', onKeyDown);
  }, [fetchAll, openImportDrawer, setTab, setPanel, toggleRail]);
}

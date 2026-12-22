import React from 'react';
import { api, type Service } from '../../api';
import { sameBranches, type BranchMap } from '../../utils/branches';

const REFRESH_MS = 5000;

/** Follows branch switches made in a terminal or IDE while the window is visible. */
export function useGitBranches(services: Service[]): BranchMap {
  const [branches, setBranches] = React.useState<BranchMap>({});
  React.useEffect(() => {
    let cancelled = false;
    let loading = false;
    async function load() {
      if (document.hidden || loading) return;
      loading = true;
      try {
        const next = await api.listGitBranches();
        if (!cancelled) setBranches((prev) => (sameBranches(prev, next) ? prev : next));
      } catch (err) {
        console.warn(err);
      } finally {
        loading = false;
      }
    }
    void load();
    const timer = window.setInterval(load, REFRESH_MS);
    window.addEventListener('focus', load);
    document.addEventListener('visibilitychange', load);
    return () => {
      cancelled = true;
      window.clearInterval(timer);
      window.removeEventListener('focus', load);
      document.removeEventListener('visibilitychange', load);
    };
  }, [services]);
  return branches;
}

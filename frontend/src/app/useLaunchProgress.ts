/** Group launches in progress, by project. */
import React from 'react';
import { api, subscribeLaunchProgress, type LaunchProgress } from '../api';

export function useLaunchProgress(): LaunchProgress[] {
  const [batches, setBatches] = React.useState<LaunchProgress[]>([]);
  React.useEffect(() => {
    let cancelled = false;
    let revision = 0;
    async function refresh() {
      const request = ++revision;
      try {
        const current = await api.getLaunchProgress();
        if (!cancelled && revision === request) setBatches(current);
      } catch (err) {
        console.warn(err);
      }
    }
    const off = subscribeLaunchProgress(refresh);
    void off.then(() => {
      if (!cancelled) void refresh();
    });
    return () => {
      cancelled = true;
      void off.then((fn) => fn());
    };
  }, []);
  return batches;
}

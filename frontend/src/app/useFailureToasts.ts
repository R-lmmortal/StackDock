/** Reports a service that fails while the window is open, until it is started again. */
import React from 'react';
import type { Service, ServiceRuntimeSnapshot } from '../api';
import { useI18n } from '../i18n';
import { isUp } from '../utils/launch';
import type { ShowToast } from './useToasts';

export function useFailureToasts({
  services,
  snapshots,
  showToast,
  closeTopic,
  onShowLog,
}: {
  services: Service[];
  snapshots: Record<string, ServiceRuntimeSnapshot>;
  showToast: ShowToast;
  closeTopic: (topic: string) => void;
  onShowLog: (serviceId: string) => void;
}) {
  const { t } = useI18n();
  const previous = React.useRef(snapshots);
  const showLog = React.useRef(onShowLog);
  showLog.current = onShowLog;

  React.useEffect(() => {
    const before = previous.current;
    previous.current = snapshots;
    for (const service of services) {
      const snap = snapshots[service.id];
      const last = before[service.id];
      if (!snap || snap === last) continue;
      const topic = `service:${service.id}`;
      if (isUp(snap) && !isUp(last)) closeTopic(topic);
      if (snap.status !== 'crashed' || !isUp(last)) continue;
      const key = snap.is_prebuilding
        ? 'failure.build'
        : snap.ready_at
          ? 'failure.crash'
          : 'failure.start';
      showToast(t(key, { name: service.name }), 'error', {
        topic,
        action: { label: t('failure.viewLog'), run: () => showLog.current(service.id) },
      });
    }
  }, [services, snapshots, showToast, closeTopic, t]);
}

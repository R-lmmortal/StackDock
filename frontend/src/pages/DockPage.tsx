import { useDockState } from './dock/useDockState';
import { DockSplit } from './dock/DockSplit';
import './dock/dock.css';
import { Welcome } from './dock/Welcome';
import { ServiceTree } from './dock/ServiceTree';
import { ServiceFeedback } from './dock/ServiceFeedback';
import { Header } from './dock/Header';
import { LogControls } from './dock/LogControls';
import { Detail } from './dock/Detail';
import { RowActions } from './dock/RowActions';
import { useI18n } from '../i18n';

export function DockPage(props: Parameters<typeof useDockState>[0]) {
  const { t } = useI18n();
  const state = useDockState(props);
  if (!props.projects.length) return <Welcome {...state} />;
  return (
    <DockSplit focused={state.logNav.focused}>
      <ServiceTree {...state} />
      <section className="dock-detail flex min-h-0 min-w-0 flex-1 flex-col bg-[var(--ds-canvas)]">
        {!state.selectedService ? (
          <div className="flex h-full flex-col items-center justify-center px-6 text-center">
            <p className="text-base font-medium">{t('dock.selectServiceTitle')}</p>
            <p className="mt-1 text-sm text-[var(--ds-fg-3)]">{t('dock.selectServiceHint')}</p>
          </div>
        ) : (
          <>
            <Header {...state} />
            <ServiceFeedback key={state.selectedService.id + ':' + state.selectedSnap?.started_at} {...state} />
            <LogControls {...state} />
            <Detail {...state} />
          </>
        )}
      </section>
      <RowActions {...state} />
    </DockSplit>
  );
}

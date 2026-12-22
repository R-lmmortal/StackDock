import { PanelLeft } from 'lucide-react';
import { EmptyState } from '../components/EmptyState';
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
          <div className="flex h-full items-center justify-center">
            <EmptyState
              icon={PanelLeft}
              title={t('dock.selectServiceTitle')}
              hint={t('dock.selectServiceHint')}
            />
          </div>
        ) : (
          <>
            <Header {...state} />
            <ServiceFeedback
              key={state.selectedService.id + ':' + state.selectedSnap?.started_at}
              {...state}
            />
            <LogControls {...state} />
            <Detail {...state} />
          </>
        )}
      </section>
      <RowActions {...state} />
    </DockSplit>
  );
}

import type { DockState } from './useDockState';
import React from 'react';
import { ArrowDownToLine } from 'lucide-react';
import { LogViewport } from '../../components/LogViewport';
import { shortKindLabel } from './labels';
import { useI18n } from '../../i18n';

const ServiceConfigEditor = React.lazy(() =>
  import('./ServiceConfigEditor').then((m) => ({ default: m.ServiceConfigEditor })),
);
const ServiceMonitorTab = React.lazy(() =>
  import('../../components/ServiceMonitorTab').then((m) => ({ default: m.ServiceMonitorTab })),
);
const ServiceOverviewTab = React.lazy(() =>
  import('../../components/ServiceOverviewTab').then((m) => ({ default: m.ServiceOverviewTab })),
);
export function Detail({
  secrets,
  telemetryByService,
  logBufferLimit,
  onToast,
  jdks,
  selectedService,
  selectedProject,
  selectedSnap,
  isSelectedRunning,
  rawLogs,
  filteredLogs,
  selectedJdkInfo,
  handleStart,
  handleBuildAction,
  handleDeleteService,
  detailTab,
  setDetailTab,
  setLevelFilter,
  logSearch,
  wordWrap,
  logNav,
  stickBottom,
  setStickBottom,
  nowMs,
}: DockState) {
  const { t } = useI18n();
  if (!selectedService) return null;
  return (
    <>
      {/* Tab Content */}
      {detailTab === 'overview' ? (
        <ServiceOverviewTab
          key={`ov-${selectedService.id}`}
          service={selectedService}
          snapshot={selectedSnap}
          logs={rawLogs}
          onStart={() => handleStart(selectedService)}
          onBuildAction={(action) => handleBuildAction(selectedService, action)}
          onJumpToLogs={(filter) => {
            if (filter) setLevelFilter(filter);
            setDetailTab('logs');
          }}
          onJumpToMonitor={() => setDetailTab('monitor')}
          onToast={onToast}
        />
      ) : detailTab === 'monitor' ? (
        <ServiceMonitorTab
          key={`mon-${selectedService.id}`}
          service={selectedService}
          snapshot={selectedSnap}
          runtimeLabel={selectedJdkInfo?.tc?.name ?? shortKindLabel(selectedService.kind)}
          liveTelemetry={telemetryByService[selectedService.id] ?? []}
          logs={rawLogs}
          nowMs={nowMs}
          onStart={() => handleStart(selectedService)}
          onJumpToLogs={(filter) => {
            if (filter) setLevelFilter(filter);
            setDetailTab('logs');
          }}
          onToast={onToast}
        />
      ) : detailTab === 'logs' ? (
        <div className="log-terminal relative mb-4 flex min-h-0 flex-1 flex-col overflow-hidden rounded-lg bg-[var(--ds-term-bg)] ring-1 ring-inset ring-[var(--ds-term-border)]">
          {/* Calm macOS Terminal Header Strip */}
          <div className="flex h-8 shrink-0 items-center justify-between gap-3 border-b border-[var(--ds-term-border)] bg-[var(--ds-term-header)] px-4 font-mono-code text-2xs text-[var(--ds-term-muted)]">
            <span className="truncate" title={selectedService.command}>
              <span className="text-[var(--ds-term-prompt)]">$</span> {selectedService.command}
            </span>
            {!stickBottom && filteredLogs.length > 0 ? (
              <button
                type="button"
                onClick={() => setStickBottom(true)}
                className="flex shrink-0 cursor-pointer items-center gap-1.5 rounded-md bg-[var(--ds-term-bg)] px-2 py-1 text-[var(--ds-term-fg)] hover:underline"
              >
                <ArrowDownToLine className="size-3.5 text-[var(--ds-term-prompt)]" />
                {logNav.unread
                  ? t('logs.unreadJump', { count: logNav.unread })
                  : t('logs.jumpLatest')}
              </button>
            ) : (
              <div className="flex shrink-0 items-center gap-3 tabular-nums">
                {selectedJdkInfo?.tc && (
                  <span className="max-w-32 truncate text-[var(--ds-term-runtime)]">
                    {selectedJdkInfo.tc.name}
                  </span>
                )}
                <span>
                  {filteredLogs.length !== rawLogs.length
                    ? t('logs.matchedPrefix', { count: filteredLogs.length })
                    : ''}
                  {t('logs.linesSummary', { count: rawLogs.length, limit: logBufferLimit })}
                </span>
              </div>
            )}
          </div>

          {/* Scrollable ANSI Terminal Viewport */}
          {filteredLogs.length === 0 ? (
            <div className="flex flex-1 flex-col items-center justify-center px-4 py-12 text-center">
              <p className="font-sans text-sm font-medium text-white/65">
                {rawLogs.length === 0 ? t('logs.readyTitle') : t('logs.noMatchTitle')}
              </p>
              <p className="mt-1 font-sans text-xs text-white/55">
                {rawLogs.length === 0 ? t('logs.readyHint') : t('logs.noMatchHint')}
              </p>
            </div>
          ) : (
            <LogViewport
              key={selectedService.id}
              logs={filteredLogs}
              wordWrap={wordWrap}
              searchQuery={logSearch.trim()}
              targetSeq={logNav.targetSeq}
              stickBottom={stickBottom}
              onStickBottomChange={setStickBottom}
            />
          )}
        </div>
      ) : (
        <ServiceConfigEditor
          key={selectedService.id}
          service={selectedService}
          project={selectedProject}
          jdks={jdks}
          secrets={secrets}
          isRunning={isSelectedRunning}
          onDelete={() => handleDeleteService(selectedService)}
          onToast={onToast}
        />
      )}
    </>
  );
}

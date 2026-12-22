import './log-controls.css';
import type { DockState } from './useDockState';
import {
  ArrowDownToLine,
  ChevronDown,
  ChevronUp,
  Download,
  Maximize2,
  Minimize2,
  Search,
  Trash2,
  WrapText,
  X,
} from 'lucide-react';
import { CopyButton, SegmentedControl } from '../../components/UiPrimitives';
import { useI18n } from '../../i18n';
import { formatShortcut } from '../../utils/platform';

function LogSearch({ logNav, filteredLogs, logSearch, setLogSearch }: DockState) {
  const { t } = useI18n();
  return (
    <div className="log-search">
      <Search size={13} />
      <input
        ref={logNav.input}
        value={logSearch}
        className="min-w-0 flex-1 outline-none"
        onChange={(e) => setLogSearch(e.target.value)}
        placeholder={t('logs.filterPlaceholder', { shortcut: formatShortcut('F') })}
        aria-label={t('logs.filterAria')}
        onKeyDown={(e) => {
          if (e.nativeEvent.isComposing || e.key !== 'Enter' || !logSearch.trim()) return;
          e.preventDefault();
          logNav.step(e.shiftKey ? -1 : 1);
        }}
      />
      {logSearch.trim() && (
        <>
          <span className="tabular-nums text-2xs text-[var(--ds-fg-2)]">
            {logNav.index + 1}/{filteredLogs.length}
          </span>
          <button
            type="button"
            aria-label={t('logs.prevMatchAria')}
            title={t('logs.prevMatchTitle')}
            disabled={!filteredLogs.length}
            onClick={() => logNav.step(-1)}
          >
            <ChevronUp size={14} />
          </button>
          <button
            type="button"
            aria-label={t('logs.nextMatchAria')}
            title={t('logs.nextMatchTitle')}
            disabled={!filteredLogs.length}
            onClick={() => logNav.step(1)}
          >
            <ChevronDown size={14} />
          </button>
        </>
      )}
      {logSearch && (
        <button
          type="button"
          aria-label={t('logs.clearSearchAria')}
          onClick={() => setLogSearch('')}
        >
          <X size={13} />
        </button>
      )}
    </div>
  );
}

function LogActions(props: DockState) {
  const { t } = useI18n();
  const { selectedService, rawLogs, handleExportLogs, onClearServiceLogs, buildPlainLogDump } =
    props;
  if (!selectedService) return null;
  return (
    <>
      <CopyButton
        text={buildPlainLogDump}
        compact
        disabled={!rawLogs.length}
        label={t('logs.copyCurrent')}
      />
      <button
        type="button"
        disabled={!rawLogs.length}
        onClick={() => handleExportLogs(selectedService)}
        aria-label={t('logs.exportAria')}
        title={t('logs.exportTitle')}
      >
        <Download size={14} />
      </button>
      <button
        type="button"
        disabled={!rawLogs.length}
        onClick={() => onClearServiceLogs(selectedService.id)}
        aria-label={t('logs.clearAria')}
        title={t('logs.clearTitle')}
      >
        <Trash2 size={14} />
      </button>
    </>
  );
}

function LogTools(props: DockState) {
  const { t } = useI18n();
  const { logNav, filteredLogs, wordWrap, setWordWrap, stickBottom, setStickBottom } = props;
  const FocusIcon = logNav.focused ? Minimize2 : Maximize2;
  const focusTitle = logNav.focused ? t('logs.exitFocus') : t('logs.enterFocus');
  return (
    <div className="log-tools">
      <button
        type="button"
        aria-label={t('logs.wrapAria')}
        aria-pressed={wordWrap}
        onClick={() => setWordWrap((v) => !v)}
        title={t('logs.wrapTitle')}
      >
        <WrapText size={14} />
      </button>
      <button
        type="button"
        aria-label={t('logs.followAria')}
        aria-pressed={stickBottom}
        onClick={() => setStickBottom(!stickBottom)}
        disabled={!filteredLogs.length}
        title={stickBottom ? t('logs.pauseFollow') : t('logs.resumeFollow')}
      >
        <ArrowDownToLine size={14} />
      </button>
      <LogActions {...props} />
      <button
        type="button"
        aria-label={focusTitle}
        title={focusTitle}
        aria-pressed={logNav.focused}
        onClick={logNav.toggleFocus}
      >
        <FocusIcon size={14} />
      </button>
    </div>
  );
}

export function LogControls(props: DockState) {
  const { t } = useI18n();
  const { detailTab, setDetailTab, levelFilter, setLevelFilter, errorCount, rawLogs, stepError } =
    props;
  const logs = detailTab === 'logs';
  const tabs = [
    ['logs', t('detail.tabLogs')],
    ['monitor', t('detail.tabMonitor')],
    ['overview', t('detail.tabOverview')],
    ['config', t('detail.tabConfig')],
  ] as const;
  return (
    <div className="detail-tabs shrink-0 pb-3">
      <div className="flex flex-wrap items-center justify-between gap-2">
        <div className="detail-switch">
          {tabs.map(([tab, label]) => (
            <button
              key={tab}
              type="button"
              aria-pressed={tab === detailTab}
              onClick={() => setDetailTab(tab)}
            >
              {label}
              {tab === 'logs' && rawLogs.length > 0 && (
                <span
                  className="font-mono-code text-2xs tabular-nums"
                  data-error={!!errorCount}
                  title={errorCount ? t('row.errorCountTitle') : t('logs.bufferLinesTitle')}
                >
                  {errorCount || rawLogs.length}
                </span>
              )}
            </button>
          ))}
        </div>
        {logs && <LogTools {...props} />}
      </div>
      {logs && (
        <div className="mt-2.5 flex items-center gap-2">
          <SegmentedControl
            size="xs"
            value={levelFilter}
            onChange={setLevelFilter}
            options={[
              { value: 'all', label: t('common.all') },
              {
                value: 'error',
                label: t('common.error'),
                count: errorCount || undefined,
                tone: 'danger',
              },
              { value: 'warn', label: t('common.warn') },
            ]}
          />
          {errorCount > 0 && (
            <div className="log-errors">
              <button
                type="button"
                aria-label={t('logs.prevErrorAria')}
                title={t('logs.prevErrorAria')}
                onClick={() => stepError(-1)}
              >
                <ChevronUp size={14} />
              </button>
              <button
                type="button"
                aria-label={t('logs.nextErrorAria')}
                title={t('logs.nextErrorAria')}
                onClick={() => stepError(1)}
              >
                <ChevronDown size={14} />
              </button>
            </div>
          )}
          <LogSearch {...props} />
        </div>
      )}
    </div>
  );
}

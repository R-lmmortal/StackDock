import React from 'react';
import {
  AlertTriangle,
  ArrowRight,
  CheckCircle2,
  ChevronDown,
  ChevronRight,
  Circle,
  Lock,
  Trash2,
} from 'lucide-react';
import type {
  ProjectRescanResult,
  RescanFieldDiff,
  ScannedServiceCandidate,
  ServiceKind,
} from '../api';
import { Button, ServiceIconBadge, Tag } from './UiPrimitives';
import { useI18n } from '../i18n';

function kindLabel(kind: ServiceKind): string {
  switch (kind) {
    case 'node':
      return 'Node.js';
    case 'java_maven':
      return 'Maven';
    case 'java_gradle':
      return 'Gradle';
    case 'java_jar':
      return 'JAR';
    case 'python':
      return 'Python';
    case 'go':
      return 'Go';
    default:
      return 'Custom';
  }
}

function kindTone(kind: ServiceKind): 'ok' | 'accent' | 'warn' {
  if (kind === 'node') return 'ok';
  if (kind === 'python' || kind === 'go' || kind === 'java_jar') return 'accent';
  return 'warn';
}

export function RescanDiffView({
  result,
  selectedAddedIdx,
  selectedChangedIds,
  selectedMissingIds,
  onToggleAdded,
  onSelectAddedBatch,
  onToggleChanged,
  onToggleMissing,
}: {
  result: ProjectRescanResult;
  selectedAddedIdx: Set<number>;
  selectedChangedIds: Set<string>;
  selectedMissingIds: Set<string>;
  onToggleAdded: (idx: number) => void;
  onSelectAddedBatch: (next: Set<number>) => void;
  onToggleChanged: (serviceId: string) => void;
  onToggleMissing: (serviceId: string) => void;
}) {
  const { t } = useI18n();
  const [showOtherAdded, setShowOtherAdded] = React.useState(false);
  const [showUnchanged, setShowUnchanged] = React.useState(false);

  const fieldLabel = (field: RescanFieldDiff['field']) => {
    switch (field) {
      case 'command':
        return t('import.rescanFieldCommand');
      case 'pre_command':
        return t('import.rescanFieldPreCommand');
      case 'expected_port':
        return t('import.rescanFieldPort');
      default:
        return field;
    }
  };

  const indexedAdded = result.added.map((cand, idx) => ({ cand, idx }));
  const runnableAdded = indexedAdded.filter((x) => x.cand.recommended);
  const otherAdded = indexedAdded.filter((x) => !x.cand.recommended);

  const isAllSynced =
    result.added.length === 0 && result.changed.length === 0 && result.missing.length === 0;

  const renderAddedRow = ({ cand, idx }: { cand: ScannedServiceCandidate; idx: number }) => {
    const checked = selectedAddedIdx.has(idx);
    return (
      <div
        key={`add-${cand.kind}-${cand.name}-${idx}`}
        onClick={() => onToggleAdded(idx)}
        className={`flex items-start gap-3 rounded-lg p-3 cursor-pointer transition-[background-color,box-shadow] duration-150 ${
          checked
            ? 'bg-[var(--ds-surface-raised)] ring-1 ring-inset ring-[var(--ds-accent)]/45'
            : 'bg-[var(--ds-surface)]/40 ring-1 ring-inset ring-[var(--ds-hairline)] [@media(hover:hover)]:hover:bg-[var(--ds-surface)]/75'
        }`}
      >
        <span className="mt-1 shrink-0">
          {checked ? (
            <CheckCircle2 className="h-4 w-4 text-[var(--ds-accent)]" />
          ) : (
            <Circle className="h-4 w-4 text-[var(--ds-fg-3)]" />
          )}
        </span>
        <ServiceIconBadge kind={cand.kind} size="sm" />
        <div className="min-w-0 flex-1 space-y-1">
          <div className="flex flex-wrap items-center gap-2">
            <span className="text-sm font-semibold text-[var(--ds-fg)]">{cand.name}</span>
            <Tag tone={kindTone(cand.kind)}>{kindLabel(cand.kind)}</Tag>
            {cand.expected_port && (
              <span className="font-mono-code text-2xs text-[var(--ds-fg-2)]">
                :{cand.expected_port}
              </span>
            )}
          </div>
          {cand.description && (
            <div className="text-xs text-[var(--ds-fg-3)]">{cand.description}</div>
          )}
          <div className="truncate rounded-sm bg-[var(--ds-canvas)] px-2.5 py-1 font-mono-code text-2xs text-[var(--ds-fg-2)]">
            {cand.command}
          </div>
        </div>
      </div>
    );
  };

  return (
    <div className="space-y-4">
      <div className="flex items-center justify-between rounded-lg bg-[var(--ds-surface)]/55 px-3.5 py-2 text-xs text-[var(--ds-fg-2)] ring-1 ring-inset ring-[var(--ds-hairline)]">
        <span>
          {t('import.rescanSummary', {
            added: result.added.length,
            changed: result.changed.length,
            unchanged: result.unchanged.length,
            missing: result.missing.length,
          })}
        </span>
      </div>

      {result.warnings.length > 0 && (
        <div className="rounded-lg bg-[var(--ds-warn-soft)] px-4 py-3 text-xs text-[var(--ds-warn-text)] space-y-1">
          {result.warnings.map((w, idx) => (
            <div key={idx} className="flex items-start gap-2">
              <AlertTriangle className="mt-0.5 h-3.5 w-3.5 shrink-0" />
              <span>{w}</span>
            </div>
          ))}
        </div>
      )}

      {isAllSynced && (
        <div className="flex items-center gap-2.5 rounded-lg bg-[var(--ds-ok-soft)] px-4 py-3.5 text-sm text-[var(--ds-ok-text)]">
          <CheckCircle2 className="h-4 w-4 shrink-0" />
          <span>{t('import.rescanUpToDate')}</span>
        </div>
      )}

      {result.added.length > 0 && (
        <div className="space-y-2">
          <div className="flex items-center justify-between">
            <span className="text-sm font-semibold text-[var(--ds-fg)]">
              {t('import.rescanAddedSection', { count: result.added.length })}
            </span>
            <div className="flex items-center gap-1">
              <Button
                size="xs"
                variant="ghost"
                onClick={() => onSelectAddedBatch(new Set(result.added.map((_, i) => i)))}
              >
                {t('import.selectAll')}
              </Button>
              <Button
                size="xs"
                variant="ghost"
                onClick={() =>
                  onSelectAddedBatch(
                    new Set(
                      result.added
                        .map((c, i) => (c.recommended ? i : -1))
                        .filter((i) => i >= 0),
                    ),
                  )
                }
              >
                {t('import.onlyRecommended')}
              </Button>
              <Button size="xs" variant="ghost" onClick={() => onSelectAddedBatch(new Set())}>
                {t('common.clear')}
              </Button>
            </div>
          </div>

          {runnableAdded.length > 0 && (
            <div className="space-y-2">{runnableAdded.map(renderAddedRow)}</div>
          )}

          {otherAdded.length > 0 && (
            <div className="space-y-2 pt-1">
              <button
                type="button"
                onClick={() => setShowOtherAdded((v) => !v)}
                className="flex w-full items-center justify-between rounded-md bg-[var(--ds-surface)]/45 px-3.5 py-2 text-xs text-[var(--ds-fg-2)] ring-1 ring-inset ring-[var(--ds-hairline)] [@media(hover:hover)]:hover:bg-[var(--ds-surface)] cursor-pointer"
              >
                <span className="flex items-center gap-1.5">
                  {showOtherAdded ? (
                    <ChevronDown className="h-3.5 w-3.5" />
                  ) : (
                    <ChevronRight className="h-3.5 w-3.5" />
                  )}
                  <span>{t('import.otherModules', { count: otherAdded.length })}</span>
                </span>
                <span className="text-2xs text-[var(--ds-fg-3)]">
                  {showOtherAdded ? t('import.collapse') : t('import.expand')}
                </span>
              </button>
              {showOtherAdded && <div className="space-y-2">{otherAdded.map(renderAddedRow)}</div>}
            </div>
          )}
        </div>
      )}

      {result.changed.length > 0 && (
        <div className="space-y-2">
          <div>
            <span className="text-sm font-semibold text-[var(--ds-fg)]">
              {t('import.rescanChangedSection', { count: result.changed.length })}
            </span>
            <p className="mt-0.5 text-xs text-[var(--ds-fg-3)]">{t('import.rescanChangedHint')}</p>
          </div>
          <div className="space-y-2">
            {result.changed.map((item) => {
              const checked = selectedChangedIds.has(item.service_id);
              return (
                <div
                  key={item.service_id}
                  onClick={() => onToggleChanged(item.service_id)}
                  className={`flex items-start gap-3 rounded-lg p-3 cursor-pointer transition-[background-color,box-shadow] duration-150 ${
                    checked
                      ? 'bg-[var(--ds-surface-raised)] ring-1 ring-inset ring-[var(--ds-warn-text)]/50'
                      : 'bg-[var(--ds-surface)]/40 ring-1 ring-inset ring-[var(--ds-hairline)] [@media(hover:hover)]:hover:bg-[var(--ds-surface)]/75'
                  }`}
                >
                  <span className="mt-1 shrink-0">
                    {checked ? (
                      <CheckCircle2 className="h-4 w-4 text-[var(--ds-warn-text)]" />
                    ) : (
                      <Circle className="h-4 w-4 text-[var(--ds-fg-3)]" />
                    )}
                  </span>
                  <ServiceIconBadge kind={item.candidate.kind} size="sm" />
                  <div className="min-w-0 flex-1 space-y-1.5">
                    <div className="flex flex-wrap items-center gap-2">
                      <span className="text-sm font-semibold text-[var(--ds-fg)]">
                        {item.service_name}
                      </span>
                      <Tag tone={kindTone(item.candidate.kind)}>
                        {kindLabel(item.candidate.kind)}
                      </Tag>
                    </div>
                    <div className="space-y-1">
                      {item.diffs.map((d) => (
                        <div
                          key={d.field}
                          className="flex flex-wrap items-center gap-1.5 rounded-sm bg-[var(--ds-canvas)] px-2.5 py-1 font-mono-code text-2xs"
                        >
                          <span className="font-sans text-[var(--ds-fg-3)]">
                            {fieldLabel(d.field)}:
                          </span>
                          <span className="truncate text-[var(--ds-fg-3)] line-through">
                            {d.current || t('import.rescanEmptyValue')}
                          </span>
                          <ArrowRight className="h-3 w-3 shrink-0 text-[var(--ds-fg-3)]" />
                          <span className="truncate text-[var(--ds-warn-text)]">
                            {d.scanned || t('import.rescanEmptyValue')}
                          </span>
                        </div>
                      ))}
                    </div>
                  </div>
                </div>
              );
            })}
          </div>
        </div>
      )}

      {result.missing.length > 0 && (
        <div className="space-y-2">
          <div>
            <span className="text-sm font-semibold text-[var(--ds-fg)]">
              {t('import.rescanMissingSection', { count: result.missing.length })}
            </span>
            <p className="mt-0.5 text-xs text-[var(--ds-fg-3)]">{t('import.rescanMissingHint')}</p>
          </div>
          <div className="space-y-2">
            {result.missing.map((item) => {
              const checked = selectedMissingIds.has(item.service_id);
              const disabled = item.is_running;
              return (
                <div
                  key={item.service_id}
                  onClick={() => {
                    if (!disabled) onToggleMissing(item.service_id);
                  }}
                  className={`flex items-start gap-3 rounded-lg p-3 transition-[background-color,box-shadow] duration-150 ${
                    disabled
                      ? 'bg-[var(--ds-surface)]/25 opacity-70 ring-1 ring-inset ring-[var(--ds-hairline)] cursor-not-allowed'
                      : checked
                        ? 'bg-[var(--ds-danger-soft)]/50 ring-1 ring-inset ring-[var(--ds-danger-text)]/50 cursor-pointer'
                        : 'bg-[var(--ds-surface)]/40 ring-1 ring-inset ring-[var(--ds-hairline)] [@media(hover:hover)]:hover:bg-[var(--ds-surface)]/75 cursor-pointer'
                  }`}
                >
                  <span className="mt-1 shrink-0">
                    {disabled ? (
                      <Lock className="h-4 w-4 text-[var(--ds-fg-3)]" />
                    ) : checked ? (
                      <Trash2 className="h-4 w-4 text-[var(--ds-danger-text)]" />
                    ) : (
                      <Circle className="h-4 w-4 text-[var(--ds-fg-3)]" />
                    )}
                  </span>
                  <ServiceIconBadge kind={item.kind} size="sm" />
                  <div className="min-w-0 flex-1 space-y-1">
                    <div className="flex flex-wrap items-center gap-2">
                      <span className="text-sm font-semibold text-[var(--ds-fg)]">
                        {item.service_name}
                      </span>
                      <Tag tone="danger">
                        {item.dir_exists
                          ? t('import.rescanNotDetected')
                          : t('import.rescanDirMissing')}
                      </Tag>
                    </div>
                    <div className="truncate font-mono-code text-2xs text-[var(--ds-fg-3)]">
                      {item.working_dir}
                    </div>
                    {disabled && (
                      <div className="text-xs text-[var(--ds-warn-text)]">
                        {t('import.rescanRunningLocked')}
                      </div>
                    )}
                  </div>
                </div>
              );
            })}
          </div>
        </div>
      )}

      {result.unchanged.length > 0 && (
        <div className="space-y-2 pt-1">
          <button
            type="button"
            onClick={() => setShowUnchanged((v) => !v)}
            className="flex w-full items-center justify-between rounded-md bg-[var(--ds-surface)]/45 px-3.5 py-2 text-xs text-[var(--ds-fg-2)] ring-1 ring-inset ring-[var(--ds-hairline)] [@media(hover:hover)]:hover:bg-[var(--ds-surface)] cursor-pointer"
          >
            <span className="flex items-center gap-1.5">
              {showUnchanged ? (
                <ChevronDown className="h-3.5 w-3.5" />
              ) : (
                <ChevronRight className="h-3.5 w-3.5" />
              )}
              <span>{t('import.rescanUnchangedToggle', { count: result.unchanged.length })}</span>
            </span>
            <span className="text-2xs text-[var(--ds-fg-3)]">
              {showUnchanged ? t('import.collapse') : t('import.expand')}
            </span>
          </button>
          {showUnchanged && (
            <div className="space-y-1.5">
              {result.unchanged.map((item) => (
                <div
                  key={item.service_id}
                  className="flex items-center justify-between gap-2 rounded-md bg-[var(--ds-surface)]/30 px-3 py-2 text-xs text-[var(--ds-fg-3)] ring-1 ring-inset ring-[var(--ds-hairline)]"
                >
                  <div className="flex min-w-0 items-center gap-2">
                    <ServiceIconBadge kind={item.candidate.kind} size="sm" />
                    <span className="truncate font-medium text-[var(--ds-fg-2)]">
                      {item.service_name}
                    </span>
                  </div>
                  <Tag tone={kindTone(item.candidate.kind)}>{kindLabel(item.candidate.kind)}</Tag>
                </div>
              ))}
            </div>
          )}
        </div>
      )}
    </div>
  );
}

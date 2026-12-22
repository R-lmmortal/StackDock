import React from 'react';
import { useVirtualizer } from '@tanstack/react-virtual';
import { openExternalUrl, type LogEntry } from '../api';
import { AnsiLine } from '../utils/ansi';
import { useI18n } from '../i18n';

/** Within this distance of the end the view counts as "at the bottom". */
const BOTTOM_THRESHOLD = 36;
/** A scroll event this soon after wheel / key / pointer input was caused by the user. */
const USER_SCROLL_WINDOW_MS = 400;

export function formatLogTime(iso: string): string {
  const d = new Date(iso);
  if (Number.isNaN(d.getTime())) return '--:--:--';
  const pad = (n: number) => String(n).padStart(2, '0');
  return `${pad(d.getHours())}:${pad(d.getMinutes())}:${pad(d.getSeconds())}`;
}

const LogRow = React.memo(function LogRow({
  entry,
  wordWrap,
  searchQuery,
  bookmarked,
  onBookmark,
  addBookmarkLabel,
  removeBookmarkLabel,
}: {
  bookmarked?: boolean;
  onBookmark?: (entry: LogEntry) => void;
  entry: LogEntry;
  wordWrap: boolean;
  searchQuery: string;
  addBookmarkLabel: string;
  removeBookmarkLabel: string;
}) {
  const isErr = entry.level === 'error';
  const isWarn = entry.level === 'warn';
  const isSys = entry.stream === 'system';
  return (
    <div
      data-log-stream={entry.stream}
      className={`console-line flex items-baseline gap-3 rounded-sm px-2 py-[1.5px] ${
        isErr
          ? 'bg-rose-500/[0.14] shadow-[inset_2px_0_#fb7185]'
          : isWarn
            ? 'bg-amber-500/[0.07] shadow-[inset_2px_0_#fbbf24]'
            : isSys
              ? 'text-sky-300/85'
              : '[@media(hover:hover)]:hover:bg-white/[0.035]'
      }`}
    >
      <span className="console-meta flex shrink-0 items-center gap-2 select-none tabular-nums text-[0.92em] text-white/60">
        <span
          className={`inline-block h-1.5 w-1.5 rounded-full ${
            isErr
              ? 'bg-rose-400'
              : isWarn
                ? 'bg-amber-400'
                : isSys
                  ? 'bg-sky-400/70'
                  : 'bg-transparent'
          }`}
        />
        {onBookmark && (
          <button
            aria-label={bookmarked ? removeBookmarkLabel : addBookmarkLabel}
            className="cursor-pointer"
            onClick={() => onBookmark(entry)}
          >
            {bookmarked ? '★' : '☆'}
          </button>
        )}
        <span className="console-clock">{formatLogTime(entry.ts)}</span>
      </span>
      <span
        className={`min-w-0 flex-1 ${
          wordWrap ? 'whitespace-pre-wrap break-words [overflow-wrap:anywhere]' : 'whitespace-pre'
        }`}
      >
        <AnsiLine
          text={entry.text}
          level={entry.level}
          searchQuery={searchQuery}
          onOpenUrl={openExternalUrl}
        />
      </span>
    </div>
  );
});

export const logKey = (entry: LogEntry) => (entry.sourceId ?? '') + ':' + entry.seq;

/** Scrollable log list that only mounts visible rows, so its cost does not grow with the buffer. */
export function LogViewport({
  logs,
  wordWrap,
  searchQuery,
  targetSeq,
  jumps = 0,
  topNote,
  stickBottom,
  onStickBottomChange,
  bookmarks,
  onBookmark,
}: {
  bookmarks?: Set<string>;
  onBookmark?: (entry: LogEntry) => void;
  logs: LogEntry[];
  wordWrap: boolean;
  searchQuery: string;
  targetSeq?: number;
  /** Changes on every jump, so that the same line can be brought back into view. */
  jumps?: number;
  /** Shown above the first line. */
  topNote?: string;
  stickBottom: boolean;
  onStickBottomChange: (stick: boolean) => void;
}) {
  const { t } = useI18n();
  const scrollRef = React.useRef<HTMLDivElement | null>(null);
  const lastScrollTop = React.useRef(0);
  const lastUserInputAt = React.useRef(-Infinity);

  const getItemKey = React.useCallback((index: number) => logKey(logs[index]), [logs]);
  // Height of a single unwrapped row: 1.65 line height + 3px padding.
  const [estimatedRowHeight] = React.useState(() => {
    const size = parseFloat(
      getComputedStyle(document.documentElement).getPropertyValue('--ds-log-size'),
    );
    return Math.round((size || 12) * 1.65 + 3);
  });
  const virtualizer = useVirtualizer({
    count: logs.length,
    getScrollElement: () => scrollRef.current,
    estimateSize: () => estimatedRowHeight,
    getItemKey,
    overscan: 12,
    paddingStart: topNote ? 38 : 12,
    paddingEnd: 12,
    // Keeps the line being read in place when old lines are dropped from the top.
    anchorTo: 'end',
    scrollEndThreshold: BOTTOM_THRESHOLD,
    useFlushSync: false,
  });

  // Row heights depend on wrapping, so cached sizes are invalid once it changes.
  React.useLayoutEffect(() => {
    virtualizer.measure();
  }, [virtualizer, wordWrap]);

  // Total size is a dependency because it changes again once new rows have been measured.
  const totalSize = virtualizer.getTotalSize();
  React.useLayoutEffect(() => {
    const el = scrollRef.current;
    if (el && stickBottom) el.scrollTop = el.scrollHeight;
  }, [logs, totalSize, stickBottom]);

  // 仅在用户切换匹配行时定位，后续追加日志不打断阅读。
  const lastTarget = React.useRef('');
  React.useLayoutEffect(() => {
    const target = `${jumps}:${targetSeq}`;
    if (target === lastTarget.current) return;
    lastTarget.current = target;
    if (targetSeq === undefined) return;
    const index = logs.findIndex((entry) => entry.seq === targetSeq);
    if (index >= 0) {
      lastUserInputAt.current = -Infinity;
      virtualizer.scrollToIndex(index, { align: 'center' });
    }
  }, [targetSeq, jumps, logs, virtualizer]);

  function handleScroll() {
    const el = scrollRef.current;
    if (!el) return;
    const movedUp = el.scrollTop < lastScrollTop.current;
    lastScrollTop.current = el.scrollTop;
    const atBottom = el.scrollHeight - el.scrollTop - el.clientHeight < BOTTOM_THRESHOLD;
    // The position also moves up on its own when old lines are dropped or rows get measured,
    // so only an upward scroll made by the user stops following.
    const byUser = performance.now() - lastUserInputAt.current < USER_SCROLL_WINDOW_MS;
    if (atBottom && byUser && !movedUp) onStickBottomChange(true);
    else if (movedUp && byUser) onStickBottomChange(false);
  }

  function markUserInput() {
    lastUserInputAt.current = performance.now();
  }

  return (
    <div
      ref={scrollRef}
      onScroll={handleScroll}
      onWheel={markUserInput}
      onKeyDown={markUserInput}
      onPointerDown={markUserInput}
      onPointerMove={(e) => {
        if (e.buttons !== 0) markUserInput();
      }}
      tabIndex={0}
      aria-label={t('logs.viewportAria')}
      className="flex-1 overflow-auto px-4 -outline-offset-2 font-mono-code text-[length:var(--ds-log-size)] leading-[1.65] text-[var(--ds-term-fg)] selectable"
    >
      <div className="relative w-full" style={{ height: totalSize }}>
        {topNote && (
          <p className="absolute inset-x-0 top-3 truncate text-center font-sans text-2xs text-[var(--ds-term-muted)] select-none">
            {topNote}
          </p>
        )}
        {virtualizer.getVirtualItems().map((item) => (
          <div
            key={item.key}
            ref={virtualizer.measureElement}
            data-index={item.index}
            data-match={targetSeq === logs[item.index].seq || undefined}
            className="absolute top-0 left-0 w-full"
            style={{ transform: `translateY(${item.start}px)` }}
          >
            <LogRow
              entry={logs[item.index]}
              bookmarked={bookmarks?.has(String(item.key))}
              onBookmark={onBookmark}
              wordWrap={wordWrap}
              searchQuery={searchQuery}
              addBookmarkLabel={t('logs.addBookmark')}
              removeBookmarkLabel={t('logs.removeBookmark')}
            />
          </div>
        ))}
      </div>
    </div>
  );
}

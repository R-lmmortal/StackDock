import type { LogEntry } from '../../api';

const MIN_TREE = 222;
const DEFAULT_TREE = 260;
const MAX_TREE = 420;
const MIN_DETAIL = 500;

export function splitBounds(width: number) {
  return { min: MIN_TREE, max: Math.max(MIN_TREE, Math.min(MAX_TREE, width - MIN_DETAIL)) };
}

export function treeWidth(width: number, preferred = DEFAULT_TREE) {
  const { min, max } = splitBounds(width);
  return Math.min(max, Math.max(min, preferred));
}

// 日志已按序号排序。用序号定位，避免旧行淘汰后跳到另一条匹配。
function lowerBound(lines: LogEntry[], seq: number) {
  let lo = 0;
  let hi = lines.length;
  while (lo < hi) {
    const mid = Math.floor((lo + hi) / 2);
    if (lines[mid].seq < seq) lo = mid + 1;
    else hi = mid;
  }
  return lo;
}

export function matchIndex(lines: LogEntry[], seq: number | null, step = 0) {
  const size = lines.length;
  if (!size) return -1;
  const position = seq === null ? size - 1 : Math.min(size - 1, lowerBound(lines, seq));
  return (position + step + size) % size;
}

/**
 * The start of the next or previous run of error lines, wrapping around. A stack trace counts once.
 * Without a position, the search starts from the end of the log.
 */
export function nextError(lines: LogEntry[], seq: number | null, direction: 1 | -1) {
  const starts = lines.filter(
    (line, i) => line.level === 'error' && lines[i - 1]?.level !== 'error',
  );
  if (!starts.length) return null;
  const from = seq ?? Infinity;
  const found =
    direction > 0
      ? (starts.find((line) => line.seq > from) ?? starts[0])
      : (starts.filter((line) => line.seq < from).at(-1) ?? starts[starts.length - 1]);
  return found.seq;
}

export function countNew(lines: LogEntry[], through: number | null) {
  return through === null ? 0 : lines.length - lowerBound(lines, through + 1);
}

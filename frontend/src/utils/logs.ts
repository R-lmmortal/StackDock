import type { LogEntry } from '../api';

export function computeWatchCursor(lines: readonly LogEntry[] | undefined, floor = 0): number {
  const lastSeq = lines && lines.length > 0 ? lines[lines.length - 1].seq : 0;
  return Math.max(lastSeq, floor);
}

export function mergeLogsWithCap(
  existing: LogEntry[],
  incoming: LogEntry[],
  cap: number,
  floor = 0,
): LogEntry[] {
  const current =
    (existing[0]?.seq ?? Infinity) <= floor ? existing.filter((e) => e.seq > floor) : existing;
  const fresh = incoming.filter((e) => e.seq > floor);
  if (!fresh.length) return current.length > cap ? current.slice(-cap) : current;
  const ordered = fresh.every(
    (e, i) => e.seq > (i ? fresh[i - 1].seq : (current.at(-1)?.seq ?? 0)),
  );
  if (ordered)
    return [
      ...current.slice(Math.max(0, current.length + fresh.length - cap)),
      ...fresh.slice(-cap),
    ];
  const bySeq = new Map(current.map((e) => [e.seq, e]));
  for (const item of fresh) bySeq.set(item.seq, item);
  return [...bySeq.values()].sort((a, b) => a.seq - b.seq).slice(-cap);
}

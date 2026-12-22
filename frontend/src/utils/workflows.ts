import type { Service, LogEntry } from '../api';
import { t } from '../i18n/core.ts';

export interface LaunchSet {
  project: string;
  name: string;
  ids: string[];
}

function matches(query: string, fields: unknown[]): boolean {
  const haystack = fields.join(' ').toLowerCase();
  return query
    .toLowerCase()
    .trim()
    .split(/\s+/)
    .every((token) => haystack.includes(token));
}

export function searchServices(services: Service[], query: string, labels: Record<string, string>) {
  return services.filter((s) =>
    matches(query, [
      s.name,
      s.kind,
      s.module_name,
      s.working_dir,
      s.expected_port,
      labels[s.project_id],
    ]),
  );
}

export function searchSets(
  sets: LaunchSet[],
  query: string,
  labels: Record<string, string>,
  kind: string,
) {
  return sets.filter((set) => matches(query, [set.name, labels[set.project], kind]));
}

export function parseVars(raw: string) {
  const vars: Record<string, string> = Object.create(null);
  for (const line of raw.split(/\r?\n/)) {
    if (!line.trim()) continue;
    const split = line.indexOf('=');
    const key = line.slice(0, split).trim();
    if (split < 1 || !/^[a-zA-Z_][a-zA-Z_0-9]*$/.test(key))
      throw new Error(t('workflow.envParseFormat'));
    if (Object.keys(vars).some((k) => k.toLowerCase() === key.toLowerCase()))
      throw new Error(t('workflow.envParseDuplicate'));
    vars[key] = line.slice(split + 1);
  }
  return vars;
}

type LogWindow = { limit: number; match?: (line: LogEntry, name: string) => boolean };

export function aggregateLogs(
  services: Service[],
  logs: Record<string, LogEntry[]>,
  options: number | LogWindow,
) {
  const { limit, match } = typeof options === 'number' ? { limit: options } : options;
  // 每个来源已按序号排列。从各来源尾部归并，只为可见的行拼接服务名。
  const streams = services.map((service) => {
    const entries = logs[service.id] ?? [];
    const ordered = entries.every((line, i) => !i || line.ts >= entries[i - 1].ts);
    const lines = ordered ? entries : [...entries].sort(compareLogs);
    let index = lines.length;
    // 只让匹配项参与归并，凑满窗口后不再扫描更早的正文。
    function previous() {
      while (--index >= 0) {
        if (!match || match(lines[index], service.name)) return lines[index];
      }
    }
    return { service, previous, entry: previous() };
  });
  const result: LogEntry[] = [];
  while (result.length < limit) {
    let latest: (typeof streams)[number] | undefined;
    for (const stream of streams) {
      if (!stream.entry) continue;
      if (!latest?.entry || compareLogs(stream.entry, latest.entry) >= 0) {
        latest = stream;
      }
    }
    if (!latest?.entry) break;
    const { service, entry } = latest;
    result.push({ ...entry, sourceId: service.id, text: '[' + service.name + '] ' + entry.text });
    if (result.length < limit) latest.entry = latest.previous();
  }
  return result.reverse();
}

function compareLogs(a: LogEntry, b: LogEntry) {
  if (a.ts === b.ts) return a.seq - b.seq;
  return a.ts < b.ts ? -1 : 1;
}

export function toggle(ids: string[], id: string) {
  return ids.includes(id) ? ids.filter((s) => s !== id) : [...ids, id];
}

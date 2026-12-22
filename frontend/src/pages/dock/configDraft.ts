import type { Service } from '../../api';
import { t } from '../../i18n/core.ts';
import { runtimeKind } from '../../utils/runtimes.ts';

interface EnvRow {
  id: number;
  key: string;
  value: string;
}

function parseEnvRows(envJson: string): EnvRow[] {
  try {
    const obj = JSON.parse(envJson || '{}');
    if (obj && typeof obj === 'object' && !Array.isArray(obj)) {
      return Object.entries(obj).map(([key, val], idx) => ({
        id: idx + 1,
        key,
        value: typeof val === 'string' ? val : String(val ?? ''),
      }));
    }
  } catch {
    // fallback empty
  }
  return [];
}

function serializeEnvRows(rows: EnvRow[]): string {
  const out: Record<string, string> = Object.create(null);
  for (const r of rows) {
    const k = r.key.trim();
    if (!k && r.value) throw new Error(t('configDraft.envKeyRequired'));
    if (Object.hasOwn(out, k)) throw new Error(t('configDraft.envKeyDuplicate'));
    if (k) out[k] = r.value;
  }
  return JSON.stringify(out);
}

export function configFields(service: Service) {
  return {
    name: service.name,
    kind: service.kind,
    rootDir: service.root_dir,
    workingDir: service.working_dir,
    moduleName: service.module_name,
    command: service.command,
    preCommand: service.pre_command,
    jdkId: service.jdk_id ?? '',
    runtimeId: service.runtime_id ?? '',
    jvmArgs: service.jvm_args,
    springProfile: service.spring_profile,
    expectedPort: String(service.expected_port ?? ''),
    autoStartOrder: String(service.auto_start_order),
    autoBuildBeforeStart: service.auto_build_before_start,
    envRows: parseEnvRows(service.env_json),
  };
}

type Fields = ReturnType<typeof configFields>;

function changedKeys(base: Fields, draft: Fields) {
  return (Object.keys(base) as (keyof Fields)[]).filter((key) => {
    if (key !== 'envRows') return base[key] !== draft[key];
    return (
      base.envRows.length !== draft.envRows.length ||
      base.envRows.some(
        (row, index) =>
          row.key !== draft.envRows[index].key || row.value !== draft.envRows[index].value,
      )
    );
  });
}

export function isDirty(base: Fields, draft: Fields) {
  return changedKeys(base, draft).length > 0;
}

export function refreshDraft(base: Fields, draft: Fields, incoming: Fields): Fields {
  const merged = { ...incoming };
  for (const key of changedKeys(base, draft)) Object.assign(merged, { [key]: draft[key] });
  return merged;
}

export function configUpdate(draft: Fields) {
  const { name, rootDir, workingDir, command, expectedPort } = draft;
  if (!name.trim() || !rootDir.trim() || !command.trim()) {
    throw new Error(t('configDraft.requiredFields'));
  }
  const port = expectedPort.trim() ? Number(expectedPort) : null;
  if (port !== null && (!Number.isInteger(port) || port < 1 || port > 65535)) {
    throw new Error(t('configDraft.portRange'));
  }
  return {
    name: name.trim(),
    kind: draft.kind,
    root_dir: rootDir.trim(),
    working_dir: workingDir.trim() || rootDir.trim(),
    module_name: draft.moduleName.trim(),
    command: command.trim(),
    pre_command: draft.preCommand.trim(),
    jdk_id: draft.kind.startsWith('java_') ? draft.jdkId || null : null,
    runtime_id: runtimeKind(draft.kind) ? draft.runtimeId || null : null,
    jvm_args: draft.jvmArgs.trim(),
    spring_profile: draft.springProfile.trim(),
    env_json: serializeEnvRows(draft.envRows),
    expected_port: port,
    auto_start_order: Number.parseInt(draft.autoStartOrder.trim(), 10) || 0,
    auto_build_before_start: draft.autoBuildBeforeStart,
  };
}

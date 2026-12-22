import React from 'react';
import {
  api,
  pickDirectory,
  type Project,
  type SecretEntryMeta,
  type Service,
  type Toolchain,
} from '../../api';

import { configFields, isDirty, refreshDraft, configUpdate } from './configDraft';
import { useLeaveConfig } from './ConfigGuard';
import { t, useI18n } from '../../i18n';
import { inheritedRuntime, runtimeKind } from '../../utils/runtimes';

type Fields = ReturnType<typeof configFields>;

function useFields(service: Service) {
  const [state, setState] = React.useState(() => {
    const base = configFields(service);
    return { base, draft: base };
  });
  React.useLayoutEffect(() => {
    const incoming = configFields(service);
    setState(({ base, draft }) => ({ base: incoming, draft: refreshDraft(base, draft, incoming) }));
  }, [service]);

  function setter<K extends keyof Fields>(key: K) {
    return (value: Fields[K]) =>
      setState((prev) => ({
        ...prev,
        draft: { ...prev.draft, [key]: value },
      }));
  }
  return { ...state, setState, setter };
}

function useSaveConfig(
  { service, isRunning, onToast }: ConfigProps,
  fields: ReturnType<typeof useFields>,
) {
  const { draft, setState } = fields;
  const isJava = draft.kind.startsWith('java_');
  const [saving, setSaving] = React.useState(false);

  async function save() {
    setSaving(true);
    try {
      const result = await api.updateService(service.id, configUpdate(draft));
      const saved = configFields(result);
      setState({ base: saved, draft: saved });
      onToast(isRunning ? t('config.savedRunning') : t('config.saved'));
      return true;
    } catch (err) {
      onToast(err instanceof Error ? err.message : t('config.saveFailed'), 'error');
      return false;
    } finally {
      setSaving(false);
    }
  }

  return { saving, save, isJava };
}

type ConfigProps = {
  service: Service;
  project?: Project;
  jdks: Toolchain[];
  toolchains: Toolchain[];
  secrets: SecretEntryMeta[];
  isRunning: boolean;
  onDelete: () => void;
  onToast: (msg: string, tone?: 'ok' | 'error') => void;
};

function useConfigFields(fields: ReturnType<typeof useFields>) {
  const {
    setter,
    draft: { envRows },
  } = fields;
  const setEnvRows = setter('envRows');

  async function handleBrowse(which: 'root' | 'working') {
    const picked = await pickDirectory(
      which === 'root' ? t('config.pickRootDir') : t('config.pickWorkDir'),
    );
    if (picked) setter(which === 'root' ? 'rootDir' : 'workingDir')(picked);
  }

  function addEnvRow() {
    const id = (envRows.at(-1)?.id ?? 0) + 1;
    setEnvRows([...envRows, { id, key: '', value: '' }]);
  }

  function updateEnvRow(id: number, field: 'key' | 'value', val: string) {
    setEnvRows(envRows.map((r) => (r.id === id ? { ...r, [field]: val } : r)));
  }

  function removeEnvRow(id: number) {
    setEnvRows(envRows.filter((r) => r.id !== id));
  }

  return {
    handleBrowse,
    addEnvRow,
    updateEnvRow,
    removeEnvRow,
    setName: setter('name'),
    setKind: (kind: Fields['kind']) => {
      setter('kind')(kind);
      // A Python environment means nothing to a Node.js service.
      if (kind !== fields.draft.kind) {
        setter('runtimeId')(kind === fields.base.kind ? fields.base.runtimeId : '');
      }
    },
    setRootDir: setter('rootDir'),
    setWorkingDir: setter('workingDir'),
    setModuleName: setter('moduleName'),
    setCommand: setter('command'),
    setPreCommand: setter('preCommand'),
    setJdkId: setter('jdkId'),
    setRuntimeId: setter('runtimeId'),
    setJvmArgs: setter('jvmArgs'),
    setSpringProfile: setter('springProfile'),
    setExpectedPort: setter('expectedPort'),
    setAutoStartOrder: setter('autoStartOrder'),
    setAutoBuildBeforeStart: setter('autoBuildBeforeStart'),
  };
}

export function useServiceConfig(props: ConfigProps) {
  const { t: tr } = useI18n();
  const { service, jdks, project, toolchains } = props;
  const fields = useFields(service);
  const { draft, base } = fields;
  const { saving, save, isJava } = useSaveConfig(props, fields);
  const dirty = isDirty(base, draft);
  const guard = useLeaveConfig(dirty, saving);
  const controls = useConfigFields(fields);
  const inherited = jdks.find((j) => j.id === project?.default_jdk_id);
  const def = jdks.find((j) => j.is_default);
  const inheritedLabel = inherited
    ? tr('config.inheritProjectJdk', { name: inherited.name })
    : def
      ? tr('config.inheritGlobalJdk', { name: def.name })
      : tr('config.inheritSystemPath');

  const runtime = runtimeKind(draft.kind);
  const inheritedTc = runtime && inheritedRuntime(runtime, project, toolchains);
  const inheritedName = inheritedTc?.tc.name ?? tr('jdk.systemPath');
  const inheritedRuntimeLabel =
    runtime === 'python'
      ? tr('config.autoPython', { name: inheritedName })
      : inheritedTc
        ? tr(
            inheritedTc.source === 'project'
              ? 'config.inheritProjectJdk'
              : 'config.inheritGlobalJdk',
            { name: inheritedName },
          )
        : tr('config.inheritSystemPath');

  return {
    ...props,
    ...draft,
    ...controls,
    guard,
    save,
    saving,
    isJava,
    dirty,
    inheritedLabel,
    runtime,
    inheritedRuntimeLabel,
  };
}

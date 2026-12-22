import { EnvFields } from './EnvFields';
import { LeaveDialog } from './ConfigGuard';
import { FolderOpen } from 'lucide-react';
import { ToolchainSelect } from '../../components/ToolchainSelect';
import { isTauriRuntime, type ServiceKind } from '../../api';
import {
  AppleSwitch,
  Button,
  ConfirmDeleteButton,
  FieldLabel,
  inputClass,
  SelectField,
} from '../../components/UiPrimitives';

import { useServiceConfig } from './useServiceConfig';
import { useI18n } from '../../i18n';
import { IS_MAC } from '../../utils/platform';

export function ServiceConfigEditor(props: Parameters<typeof useServiceConfig>[0]) {
  const { t } = useI18n();
  const form = useServiceConfig(props);
  const {
    isJava,
    handleBrowse,
    guard,
    save,
    dirty,
    inheritedLabel,
    jdks,
    toolchains,
    runtime,
    inheritedRuntimeLabel,
    runtimeId,
    setRuntimeId,
    isRunning,
    onDelete,
    name,
    setName,
    kind,
    setKind,
    rootDir,
    setRootDir,
    workingDir,
    setWorkingDir,
    moduleName,
    setModuleName,
    command,
    setCommand,
    preCommand,
    setPreCommand,
    jdkId,
    setJdkId,
    jvmArgs,
    setJvmArgs,
    springProfile,
    setSpringProfile,
    expectedPort,
    setExpectedPort,
    autoStartOrder,
    setAutoStartOrder,
    autoBuildBeforeStart,
    setAutoBuildBeforeStart,
    saving,
  } = form;
  return (
    <form
      onSubmit={(event) => {
        event.preventDefault();
        if (!saving) void save();
      }}
      className="flex min-h-0 flex-1 flex-col"
    >
      <LeaveDialog guard={guard} save={save} saving={saving} />
      <div inert={saving} className="@container detail-scroll flex-1 overflow-y-auto pb-6">
        <div className="grid grid-cols-1 items-start gap-5 @min-[74rem]:grid-cols-2">
          {/* Group 1: Identity & Commands */}
          <div className="rounded-xl bg-[var(--ds-surface)]/55 p-5 ring-1 ring-inset ring-[var(--ds-hairline)] space-y-4">
            <h3 className="text-sm font-semibold text-[var(--ds-fg)]">{t('config.sectionBasic')}</h3>

            <div className="grid grid-cols-2 gap-3.5 @min-[36rem]:grid-cols-3">
              <FieldLabel label={t('config.serviceName')}>
                <input
                  value={name}
                  onChange={(e) => setName(e.target.value)}
                  className={inputClass}
                />
              </FieldLabel>
              <FieldLabel label={t('config.serviceKind')}>
                <SelectField value={kind} onChange={(e) => setKind(e.target.value as ServiceKind)}>
                  <option value="node">Node.js</option>
                  <option value="java_maven">Java Maven</option>
                  <option value="java_gradle">Java Gradle</option>
                  <option value="java_jar">Java JAR</option>
                  <option value="python">Python</option>
                  <option value="go">Go</option>
                  <option value="custom">{t('kind.custom')}</option>
                </SelectField>
              </FieldLabel>
              <div className="col-span-2 grid grid-cols-2 gap-2.5 @min-[36rem]:col-span-1">
                <FieldLabel label={t('config.expectedPort')}>
                  <input
                    value={expectedPort}
                    onChange={(e) => setExpectedPort(e.target.value)}
                    placeholder="8080"
                    className={`${inputClass} font-mono-code`}
                  />
                </FieldLabel>
                <FieldLabel label={t('config.startOrder')}>
                  <input
                    type="number"
                    value={autoStartOrder}
                    onChange={(e) => setAutoStartOrder(e.target.value)}
                    className={`${inputClass} font-mono-code`}
                  />
                </FieldLabel>
              </div>
            </div>

            <div className="space-y-3.5">
              <FieldLabel label={t('config.startCommand')}>
                <input
                  value={command}
                  onChange={(e) => setCommand(e.target.value)}
                  className={`${inputClass} font-mono-code`}
                />
              </FieldLabel>
              <FieldLabel label={t('config.prebuildCommand')} hint={t('config.prebuildHint')}>
                <input
                  value={preCommand}
                  onChange={(e) => setPreCommand(e.target.value)}
                  placeholder={
                    IS_MAC
                      ? './mvnw -pl gateway -am install -DskipTests'
                      : 'mvnw.cmd -pl gateway -am install -DskipTests'
                  }
                  className={`${inputClass} font-mono-code`}
                />
              </FieldLabel>
            </div>

            <div className="flex items-center justify-between gap-4 rounded-md bg-[var(--ds-canvas)]/70 px-3.5 py-2.5 ring-1 ring-inset ring-[var(--ds-hairline)]">
              <div>
                <div className="text-sm font-medium text-[var(--ds-fg)]">
                  {t('config.autoBuildTitle')}
                </div>
                <p className="mt-0.5 text-xs text-[var(--ds-fg-3)]">
                  {t('config.autoBuildDesc')}
                </p>
              </div>
              <AppleSwitch
                checked={autoBuildBeforeStart}
                onChange={setAutoBuildBeforeStart}
                label={t('config.autoBuildTitle')}
              />
            </div>

            <div className="grid grid-cols-1 gap-3.5 @min-[36rem]:grid-cols-2">
              <FieldLabel label={t('config.rootDir')} hint={t('config.rootDirHint')}>
                <div className="flex gap-1.5">
                  <input
                    value={rootDir}
                    onChange={(e) => setRootDir(e.target.value)}
                    className={`${inputClass} font-mono-code`}
                  />
                  {isTauriRuntime() && (
                    <Button
                      type="button"
                      size="md"
                      variant="secondary"
                      onClick={() => handleBrowse('root')}
                    >
                      <FolderOpen className="h-3.5 w-3.5" />
                    </Button>
                  )}
                </div>
              </FieldLabel>
              <FieldLabel label={t('config.workingDir')}>
                <div className="flex gap-1.5">
                  <input
                    value={workingDir}
                    onChange={(e) => setWorkingDir(e.target.value)}
                    className={`${inputClass} font-mono-code`}
                  />
                  {isTauriRuntime() && (
                    <Button
                      type="button"
                      size="md"
                      variant="secondary"
                      onClick={() => handleBrowse('working')}
                    >
                      <FolderOpen className="h-3.5 w-3.5" />
                    </Button>
                  )}
                </div>
              </FieldLabel>
            </div>
          </div>

          {/* Second column when wide: runtime and environment */}
          <div className="min-w-0 space-y-5">
            {/* Group 2: Java Runtime */}
            {isJava && (
              <div className="rounded-xl bg-[var(--ds-surface)]/55 p-5 ring-1 ring-inset ring-[var(--ds-hairline)] space-y-4">
                <div className="flex items-center justify-between gap-2">
                  <h3 className="text-sm font-semibold text-[var(--ds-fg)]">
                    {t('config.sectionJava')}
                  </h3>
                  <span className="text-2xs text-[var(--ds-fg-3)]">
                    {t('config.javaPriorityHint')}
                  </span>
                </div>
                <div className="grid grid-cols-2 gap-3.5 @min-[36rem]:grid-cols-3 [&>label:first-child]:col-span-2 @min-[36rem]:[&>label:first-child]:col-span-1">
                  <FieldLabel label={t('config.jdkVersion')}>
                    <SelectField value={jdkId} onChange={(e) => setJdkId(e.target.value)}>
                      <option value="">{inheritedLabel}</option>
                      {jdks.map((tc) => (
                        <option key={tc.id} value={tc.id}>
                          {tc.name} {tc.version ? `(${tc.version})` : ''}
                        </option>
                      ))}
                    </SelectField>
                  </FieldLabel>
                  <FieldLabel label="Spring Profile">
                    <input
                      value={springProfile}
                      onChange={(e) => setSpringProfile(e.target.value)}
                      placeholder="dev / local"
                      className={`${inputClass} font-mono-code`}
                    />
                  </FieldLabel>
                  <FieldLabel label={t('config.modulePath')}>
                    <input
                      value={moduleName}
                      onChange={(e) => setModuleName(e.target.value)}
                      placeholder="services/user-service"
                      className={`${inputClass} font-mono-code`}
                    />
                  </FieldLabel>
                </div>
                <FieldLabel label={t('config.jvmArgs')} hint={t('config.jvmArgsHint')}>
                  <input
                    value={jvmArgs}
                    onChange={(e) => setJvmArgs(e.target.value)}
                    placeholder="-Xms256m -Xmx512m"
                    className={`${inputClass} font-mono-code`}
                  />
                </FieldLabel>
              </div>
            )}

            {runtime && (
              <div className="rounded-xl bg-[var(--ds-surface)]/55 p-5 ring-1 ring-inset ring-[var(--ds-hairline)] space-y-4">
                <div className="flex items-center justify-between gap-2">
                  <h3 className="shrink-0 text-sm font-semibold text-[var(--ds-fg)]">
                    {t('config.sectionRuntime')}
                  </h3>
                  <span className="text-right text-2xs text-[var(--ds-fg-3)]">
                    {runtime === 'python'
                      ? t('config.pythonPriorityHint')
                      : t('config.javaPriorityHint')}
                  </span>
                </div>
                <FieldLabel label={t(`runtime.${runtime}`)}>
                  <ToolchainSelect
                    value={runtimeId}
                    onChange={setRuntimeId}
                    toolchains={toolchains.filter((tc) => tc.kind === runtime)}
                    inherit={inheritedRuntimeLabel}
                  />
                </FieldLabel>
              </div>
            )}

            <EnvFields {...form} />
          </div>
        </div>
      </div>

      {/* Sticky Footer Action Bar */}
      <div className="detail-scroll flex shrink-0 items-center justify-between gap-3 border-t border-[var(--ds-hairline)] bg-[var(--ds-canvas)] py-3">
        <div className="flex items-center gap-3">
          <ConfirmDeleteButton
            size="sm"
            quiet
            label={t('more.removeService')}
            confirmLabel={t('common.confirmRemoveQuestion')}
            onConfirm={onDelete}
          />
          {dirty && (
            <span className="rounded-md bg-[var(--ds-warn-soft)] px-2 py-1 text-xs font-medium text-[var(--ds-warn-text)]">
              {t('common.unsaved')}
            </span>
          )}
          <span className="save-hint text-xs text-[var(--ds-fg-3)]">
            {isRunning ? t('config.runningHint') : t('config.stoppedHint')}
          </span>
        </div>
        <Button type="submit" size="sm" variant="accent" disabled={saving}>
          {saving ? t('common.saving') : t('config.saveBtn')}
        </Button>
      </div>
    </form>
  );
}

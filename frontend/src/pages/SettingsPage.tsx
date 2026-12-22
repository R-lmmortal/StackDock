import React from 'react';
import { FolderOpen } from 'lucide-react';
import { api, isTauriRuntime, type Settings, type SettingsUpdateIn, type SystemFont } from '../api';
import type { ThemeSetting } from '../app/useTheme';
import { UpdateCheck } from '../components/UpdateCheck';
import { FontPicker } from '../components/FontPicker';
import { LicenseNotices } from '../components/LicenseNotices';
import {
  AppleSwitch,
  Button,
  CopyButton,
  inputClass,
  Kbd,
  SegmentedControl,
  selectClass,
} from '../components/UiPrimitives';
import {
  DEFAULT_APPEARANCE,
  LOG_FONT_SIZES,
  UI_FONT_SIZES,
  type Appearance,
} from '../utils/appearance';
import { useI18n, type LocaleSetting, type MessageKey } from '../i18n';
import { MOD_KEY } from '../utils/platform';

const SHORTCUTS: Array<{ keys: string[]; labelKey: MessageKey }> = [
  { keys: [MOD_KEY, '1'], labelKey: 'settings.scDock' },
  { keys: [MOD_KEY, '2'], labelKey: 'settings.scOverview' },
  { keys: [MOD_KEY, '3'], labelKey: 'settings.scPorts' },
  { keys: [MOD_KEY, '4'], labelKey: 'settings.scToolchains' },
  { keys: [MOD_KEY, '5'], labelKey: 'settings.scSettings' },
  { keys: [MOD_KEY, 'K'], labelKey: 'settings.scSearch' },
  { keys: [MOD_KEY, 'B'], labelKey: 'settings.scRail' },
  { keys: [MOD_KEY, 'O'], labelKey: 'settings.scImport' },
  { keys: [MOD_KEY, 'R'], labelKey: 'settings.scRefresh' },
  { keys: ['Esc'], labelKey: 'settings.scEsc' },
];

const BUFFER_PRESETS = [1000, 3000, 5000, 10000];

function SettingRow({
  title,
  hint,
  children,
}: {
  title: string;
  hint: string;
  children: React.ReactNode;
}) {
  return (
    <div className="flex flex-col justify-between gap-3 px-5 py-3.5 sm:flex-row sm:items-center">
      <div className="min-w-0">
        <div className="text-sm font-medium text-[var(--ds-fg)]">{title}</div>
        <p className="mt-0.5 text-xs text-[var(--ds-fg-3)]">{hint}</p>
      </div>
      <div className="shrink-0">{children}</div>
    </div>
  );
}

/** Font family and size; every change applies and saves at once, like the theme. */
function FontSettings({
  settings,
  onChange,
}: {
  settings: Settings;
  onChange: (patch: Partial<Appearance>) => void;
}) {
  const { t } = useI18n();
  const [fonts, setFonts] = React.useState<SystemFont[]>([]);

  React.useEffect(() => {
    let cancelled = false;
    api
      .listSystemFonts()
      .then((list) => {
        if (!cancelled) setFonts(list);
      })
      .catch(() => {
        // The bundled fonts stay selectable.
      });
    return () => {
      cancelled = true;
    };
  }, []);

  const uiFonts = React.useMemo(() => fonts.map((f) => f.family), [fonts]);
  const codeFonts = React.useMemo(
    () => fonts.filter((f) => f.monospace).map((f) => f.family),
    [fonts],
  );
  const sizeOptions = (sizes: number[]) =>
    sizes.map((n) => ({ value: String(n), label: String(n) }));
  const isDefault = (Object.keys(DEFAULT_APPEARANCE) as Array<keyof Appearance>).every(
    (key) => settings[key] === DEFAULT_APPEARANCE[key],
  );

  return (
    <section className="space-y-2.5">
      <div className="flex h-7 items-center justify-between px-1">
        <h2 className="text-sm font-semibold text-[var(--ds-fg)]">{t('settings.groupFonts')}</h2>
        {!isDefault && (
          <Button size="xs" variant="ghost" onClick={() => onChange(DEFAULT_APPEARANCE)}>
            {t('settings.resetDefaults')}
          </Button>
        )}
      </div>
      <div className="divide-y divide-[var(--ds-hairline)] rounded-xl bg-[var(--ds-card-bg)] shadow-[var(--ds-card-shadow)] ring-1 ring-inset ring-[var(--ds-hairline)]">
        <SettingRow title={t('settings.uiFontTitle')} hint={t('settings.uiFontHint')}>
          <FontPicker
            label={t('settings.uiFontTitle')}
            defaultLabel={t('settings.uiFontDefault')}
            fonts={uiFonts}
            value={settings.ui_font}
            onChange={(ui_font) => onChange({ ui_font })}
          />
        </SettingRow>
        <SettingRow title={t('settings.codeFontTitle')} hint={t('settings.codeFontHint')}>
          <FontPicker
            label={t('settings.codeFontTitle')}
            defaultLabel={t('settings.codeFontDefault')}
            fonts={codeFonts}
            value={settings.code_font}
            onChange={(code_font) => onChange({ code_font })}
          />
        </SettingRow>
        <SettingRow title={t('settings.uiFontSizeTitle')} hint={t('settings.uiFontSizeHint')}>
          <SegmentedControl
            value={String(settings.ui_font_size)}
            onChange={(v) => onChange({ ui_font_size: Number(v) })}
            options={sizeOptions(UI_FONT_SIZES)}
          />
        </SettingRow>
        <SettingRow title={t('settings.logFontSizeTitle')} hint={t('settings.logFontSizeHint')}>
          <SegmentedControl
            value={String(settings.log_font_size)}
            onChange={(v) => onChange({ log_font_size: Number(v) })}
            options={sizeOptions(LOG_FONT_SIZES)}
          />
        </SettingRow>
        <div className="px-5 py-3.5">
          <div className="rounded-md bg-[var(--ds-term-bg)] px-3.5 py-2.5 font-mono-code text-[length:var(--ds-log-size)] leading-[1.65] text-[var(--ds-term-fg)]">
            <div className="truncate">{t('settings.fontPreviewLine1')}</div>
            <div className="truncate">{'const url = "http://localhost:5173"; // 0O 1lI'}</div>
          </div>
        </div>
      </div>
    </section>
  );
}

/** Saves once the field loses focus, and says so in place when the value cannot be saved. */
function BufferLinesField({ saved, onSave }: { saved: number; onSave: (lines: number) => void }) {
  const { t } = useI18n();
  const [draft, setDraft] = React.useState(String(saved));
  React.useEffect(() => setDraft(String(saved)), [saved]);
  const lines = Number(draft);
  const valid = Number.isInteger(lines) && lines >= 200 && lines <= 20000;

  const commit = () => {
    if (valid && lines !== saved) onSave(lines);
  };
  // Leaving the page with a shortcut removes the field without a blur event.
  const commitRef = React.useRef(commit);
  commitRef.current = commit;
  React.useEffect(() => () => commitRef.current(), []);

  return (
    <div className="flex shrink-0 flex-col items-end gap-1.5 self-start sm:self-center">
      <div className="flex items-center gap-2">
        <div className="hidden sm:block">
          <SegmentedControl
            size="xs"
            value={BUFFER_PRESETS.includes(lines) ? String(lines) : ''}
            onChange={(v) => {
              setDraft(v);
              onSave(Number(v));
            }}
            options={BUFFER_PRESETS.map((n) => ({ value: String(n), label: String(n) }))}
          />
        </div>
        <input
          type="number"
          min={200}
          max={20000}
          step={100}
          aria-label={t('settings.bufferLinesAria')}
          aria-invalid={!valid}
          value={draft}
          onChange={(e) => setDraft(e.target.value)}
          onBlur={commit}
          onKeyDown={(e) => {
            if (e.key === 'Enter') commit();
          }}
          className={`${inputClass} w-[76px] px-2.5 text-center font-mono-code tabular-nums [appearance:textfield] [&::-webkit-inner-spin-button]:appearance-none [&::-webkit-outer-spin-button]:appearance-none`}
        />
      </div>
      {!valid && (
        <p role="alert" className="text-2xs text-[var(--ds-danger-text)]">
          {t('settings.bufferLinesInvalid')}
        </p>
      )}
    </div>
  );
}

const THEMES: Array<{ mode: ThemeSetting; labelKey: MessageKey }> = [
  { mode: 'auto', labelKey: 'settings.themeAuto' },
  { mode: 'light', labelKey: 'settings.themeLight' },
  { mode: 'dark', labelKey: 'settings.themeDark' },
];

/** macOS System Settings inspired miniature window theme thumbnail */
function ThemePreviewCard({
  mode,
  label,
  selected,
  onSelect,
}: {
  mode: ThemeSetting;
  label: string;
  selected: boolean;
  onSelect: () => void;
}) {
  return (
    <button
      type="button"
      onClick={onSelect}
      aria-pressed={selected}
      className="group flex flex-col items-center gap-2 cursor-pointer active:scale-[0.98] transition-transform duration-150"
    >
      <div
        className={`relative h-[68px] w-[108px] overflow-hidden rounded-lg transition-shadow duration-150 ${
          selected
            ? 'ring-2 ring-[var(--ds-accent)] ring-offset-2 ring-offset-[var(--ds-canvas)]'
            : 'ring-1 ring-[var(--ds-hairline-strong)] [@media(hover:hover)]:group-hover:ring-[var(--ds-fg-3)]'
        }`}
      >
        <MiniWindow isDark={mode === 'dark'} />
        {mode === 'auto' && (
          <div className="absolute inset-0 [clip-path:inset(0_0_0_50%)]">
            <MiniWindow isDark />
          </div>
        )}
      </div>
      <span
        className={`text-xs font-medium ${
          selected ? 'text-[var(--ds-fg)]' : 'text-[var(--ds-fg-3)]'
        }`}
      >
        {label}
      </span>
    </button>
  );
}

function MiniWindow({ isDark }: { isDark: boolean }) {
  return (
    <div className={`h-full p-1.5 ${isDark ? 'bg-[#1c1d21]' : 'bg-[#e9eaee]'}`}>
      <div className="flex h-full gap-1.5">
        {/* Mini sidebar */}
        <div className="flex w-6 flex-col gap-1 pt-0.5">
          <div className="mb-0.5 flex items-center gap-[2.5px]">
            <span className="h-[4px] w-[4px] rounded-full bg-[#ff5f57]" />
            <span className="h-[4px] w-[4px] rounded-full bg-[#febc2e]" />
            <span className="h-[4px] w-[4px] rounded-full bg-[#28c840]" />
          </div>
          <span className={`h-1.5 w-4 rounded-full ${isDark ? 'bg-white/28' : 'bg-black/22'}`} />
          <span className={`h-1.5 w-4.5 rounded-full ${isDark ? 'bg-white/14' : 'bg-black/10'}`} />
          <span className={`h-1.5 w-3.5 rounded-full ${isDark ? 'bg-white/14' : 'bg-black/10'}`} />
        </div>
        {/* Mini floating cabin */}
        <div
          className={`flex-1 rounded-sm p-1.5 ${isDark ? 'bg-[#26282e]' : 'bg-white shadow-xs'}`}
        >
          <div className="flex items-center gap-1">
            <span className="h-1.5 w-1.5 rounded-full bg-emerald-400" />
            <span className={`h-1.5 w-8 rounded-full ${isDark ? 'bg-white/30' : 'bg-black/20'}`} />
          </div>
          <div className={`mt-2 h-6 rounded-sm ${isDark ? 'bg-[#141519]' : 'bg-[#1e2026]'}`} />
        </div>
      </div>
    </div>
  );
}

/** Access for AI clients on this machine. */
function McpSettings({
  settings,
  executable,
  onChange,
}: {
  settings: Settings;
  executable: string;
  onChange: (patch: SettingsUpdateIn) => void;
}) {
  const { t } = useI18n();
  const codex = `[mcp_servers.stackdock]\ncommand = ${JSON.stringify(executable)}\nargs = ["--mcp"]`;
  const json = { mcpServers: { stackdock: { command: executable, args: ['--mcp'] } } };
  return (
    <section className="space-y-2.5">
      <h2 className="px-1 text-sm font-semibold text-[var(--ds-fg)]">{t('mcp.title')}</h2>
      <div className="divide-y divide-[var(--ds-hairline)] rounded-xl bg-[var(--ds-card-bg)] shadow-[var(--ds-card-shadow)] ring-1 ring-inset ring-[var(--ds-hairline)]">
        <SettingRow title={t('mcp.connect')} hint={t('mcp.connectHint')}>
          <AppleSwitch
            checked={settings.mcp_enabled}
            label={t('mcp.connect')}
            onChange={(mcp_enabled) => onChange({ mcp_enabled, mcp_control: false })}
          />
        </SettingRow>
        {settings.mcp_enabled && (
          <>
            <SettingRow title={t('mcp.control')} hint={t('mcp.controlHint')}>
              <AppleSwitch
                checked={settings.mcp_control}
                label={t('mcp.control')}
                onChange={(mcp_control) => onChange({ mcp_control })}
              />
            </SettingRow>
            <div className="flex items-center gap-3 px-5 py-3.5">
              <code className="min-w-0 flex-1 break-all font-mono-code text-xs text-[var(--ds-fg-2)]">
                {executable} --mcp
              </code>
              <CopyButton label={t('mcp.codex')} text={codex} />
              <CopyButton label={t('mcp.copy')} text={JSON.stringify(json, null, 2)} />
            </div>
          </>
        )}
      </div>
    </section>
  );
}

export function SettingsPage({
  settings,
  themeSetting,
  localeSetting,
  onChange,
  onToast,
}: {
  settings: Settings | null;
  themeSetting: ThemeSetting;
  localeSetting: LocaleSetting;
  /** Applies and saves at once; there is no separate save step. */
  onChange: (patch: SettingsUpdateIn) => void;
  onToast: (msg: string, tone?: 'ok' | 'error') => void;
}) {
  const { t } = useI18n();
  async function handleOpenDataDir() {
    try {
      await api.openDataDir();
    } catch (err) {
      onToast(err instanceof Error ? err.message : t('common.openDirFailed'), 'error');
    }
  }

  if (!settings) return <div className="p-4 text-sm">{t('common.loading')}</div>;
  const { health } = settings;
  return (
    <div className="h-full overflow-y-auto">
      <div className="mx-auto max-w-[700px] space-y-7 px-6 py-7">
        {/* Group 1: Appearance (macOS System Settings visual thumbnails) */}
        <section className="space-y-2.5">
          <h2 className="px-1 text-sm font-semibold text-[var(--ds-fg)]">
            {t('settings.groupAppearance')}
          </h2>
          <div className="shadow-[var(--ds-card-shadow)] divide-y divide-[var(--ds-hairline)] rounded-xl bg-[var(--ds-card-bg)] ring-1 ring-inset ring-[var(--ds-hairline)]">
            <SettingRow title={t('settings.languageTitle')} hint={t('settings.languageHint')}>
              <SegmentedControl<LocaleSetting>
                value={localeSetting}
                onChange={(locale) => onChange({ locale })}
                options={[
                  { value: 'auto', label: t('settings.langAuto') },
                  { value: 'zh-CN', label: t('settings.langZh') },
                  { value: 'en', label: t('settings.langEn') },
                ]}
              />
            </SettingRow>

            <div className="flex flex-col justify-between gap-4 px-5 py-4 sm:flex-row sm:items-center">
              <div>
                <div className="text-sm font-medium text-[var(--ds-fg)]">
                  {t('settings.themeTitle')}
                </div>
                <p className="mt-0.5 text-xs text-[var(--ds-fg-3)]">{t('settings.themeHint')}</p>
              </div>
              <div className="flex items-center gap-4 self-start sm:self-center">
                {THEMES.map(({ mode, labelKey }) => (
                  <ThemePreviewCard
                    key={mode}
                    mode={mode}
                    label={t(labelKey)}
                    selected={themeSetting === mode}
                    onSelect={() => onChange({ theme: mode })}
                  />
                ))}
              </div>
            </div>

            <div className="flex items-center justify-between gap-6 px-5 py-4">
              <div>
                <div className="text-sm font-medium text-[var(--ds-fg)]">
                  {t('settings.closeToTrayTitle')}
                </div>
                <p className="mt-0.5 text-xs text-[var(--ds-fg-3)]">
                  {t('settings.closeToTrayHint')}
                </p>
              </div>
              <AppleSwitch
                checked={settings.close_to_tray}
                onChange={(close_to_tray) => onChange({ close_to_tray })}
                label={t('settings.closeToTrayAria')}
              />
            </div>

            <div className="flex items-center justify-between gap-6 px-5 py-4">
              <div>
                <div className="text-sm font-medium text-[var(--ds-fg)]">
                  {t('settings.autoStartTitle')}
                </div>
                <p className="mt-0.5 text-xs text-[var(--ds-fg-3)]">
                  {t('settings.autoStartHint')}
                </p>
              </div>
              <AppleSwitch
                checked={settings.auto_start}
                onChange={(auto_start) => onChange({ auto_start })}
                label={t('settings.autoStartTitle')}
              />
            </div>

            <div className="flex items-center justify-between gap-6 px-5 py-4">
              <div>
                <div className="text-sm font-medium text-[var(--ds-fg)]">
                  {t('settings.startMinimizedTitle')}
                </div>
                <p className="mt-0.5 text-xs text-[var(--ds-fg-3)]">
                  {t('settings.startMinimizedHintPre')}
                  <code className="rounded-sm bg-[var(--ds-canvas)] px-1 py-0.5 font-mono-code text-2xs">
                    --minimized
                  </code>
                  {t('settings.startMinimizedHintPost')}
                </p>
              </div>
              <AppleSwitch
                checked={settings.start_minimized}
                onChange={(start_minimized) => onChange({ start_minimized })}
                label={t('settings.startMinimizedTitle')}
              />
            </div>
          </div>
        </section>

        <FontSettings settings={settings} onChange={onChange} />

        {/* Group 2: Process Engine & Logging */}
        <section className="space-y-2.5">
          <h2 className="px-1 text-sm font-semibold text-[var(--ds-fg)]">
            {t('settings.groupProcess')}
          </h2>
          <div className="shadow-[var(--ds-card-shadow)] divide-y divide-[var(--ds-hairline)] rounded-xl bg-[var(--ds-card-bg)] ring-1 ring-inset ring-[var(--ds-hairline)]">
            <SettingRow title={t('logs.palette')} hint={t('logs.paletteHint')}>
              <SegmentedControl<Settings['log_theme']>
                value={settings.log_theme}
                onChange={(log_theme) => onChange({ log_theme })}
                options={THEMES.map(({ mode, labelKey }) => ({ value: mode, label: t(labelKey) }))}
              />
            </SettingRow>
            <SettingRow title={t('logs.native')} hint={t('logs.nativeHint')}>
              <AppleSwitch
                checked={settings.native_console}
                onChange={(native_console) => onChange({ native_console })}
                label={t('logs.native')}
              />
            </SettingRow>
            <SettingRow title={t('logs.time')} hint={t('logs.timeHint')}>
              <AppleSwitch
                checked={settings.log_timestamps}
                onChange={(log_timestamps) => onChange({ log_timestamps })}
                label={t('logs.time')}
              />
            </SettingRow>

            <div className="flex flex-col justify-between gap-3 px-5 py-4 sm:flex-row sm:items-center">
              <div className="min-w-0">
                <div className="text-sm font-medium text-[var(--ds-fg)]">
                  {t('settings.bufferLinesTitle')}
                </div>
                <p className="mt-0.5 text-xs text-[var(--ds-fg-3)]">
                  {t('settings.bufferLinesHint')}
                </p>
              </div>
              <BufferLinesField
                saved={settings.log_buffer_lines}
                onSave={(log_buffer_lines) => onChange({ log_buffer_lines })}
              />
            </div>

            <div className="flex items-center justify-between gap-6 px-5 py-4">
              <div>
                <div className="text-sm font-medium text-[var(--ds-fg)]">
                  {t('settings.javaUtf8TitlePre')}
                  <code className="rounded-sm bg-[var(--ds-canvas)] px-1.5 py-0.5 font-mono-code text-xs">
                    -Dfile.encoding=UTF-8
                  </code>
                </div>
                <p className="mt-0.5 text-xs text-[var(--ds-fg-3)]">{t('settings.javaUtf8Hint')}</p>
              </div>
              <AppleSwitch
                checked={settings.java_default_utf8}
                onChange={(java_default_utf8) => onChange({ java_default_utf8 })}
                label={t('settings.javaUtf8Aria')}
              />
            </div>
          </div>
        </section>

        <section className="space-y-2.5">
          <h2 className="px-1 text-sm font-semibold text-[var(--ds-fg)]">{t('health.title')}</h2>
          <div className="divide-y divide-[var(--ds-hairline)] rounded-xl bg-[var(--ds-card-bg)] shadow-[var(--ds-card-shadow)] ring-1 ring-inset ring-[var(--ds-hairline)]">
            <SettingRow title={t('health.enable')} hint={t('health.hint')}>
              <AppleSwitch
                checked={health.enabled}
                label={t('health.enable')}
                onChange={(enabled) => onChange({ health: { ...health, enabled } })}
              />
            </SettingRow>
            {health.enabled && (
              <div className="grid grid-cols-1 gap-3 px-5 py-3 sm:grid-cols-3">
                {(
                  [
                    ['interval_secs', 'health.interval', [5, 10, 15, 30, 60, 120, 300]],
                    ['timeout_ms', 'health.timeoutMs', [200, 500, 1000, 2000, 3000, 5000]],
                    ['threshold', 'health.threshold', [1, 2, 3, 4, 5, 6, 7, 8, 9, 10]],
                  ] as const
                ).map(([key, label, values]) => (
                  <label key={key} className="space-y-1 text-xs text-[var(--ds-fg-2)]">
                    <span>{t(label)}</span>
                    <select
                      className={selectClass}
                      value={health[key]}
                      onChange={(event) => {
                        const value = Number(event.target.value);
                        onChange({ health: { ...health, [key]: value } });
                      }}
                    >
                      {values.map((value) => (
                        <option key={value} value={value}>
                          {value}
                        </option>
                      ))}
                    </select>
                  </label>
                ))}
              </div>
            )}
            <SettingRow title={t('health.notify')} hint={t('health.notifyHint')}>
              <AppleSwitch
                checked={settings.notifications}
                onChange={(notifications) => onChange({ notifications })}
                label={t('health.notify')}
              />
            </SettingRow>
          </div>
        </section>

        {settings.mcp_executable && (
          <McpSettings
            settings={settings}
            executable={settings.mcp_executable}
            onChange={onChange}
          />
        )}

        {isTauriRuntime() && <UpdateCheck current={settings.app_version} />}

        {/* Group 3: Storage */}
        <section className="space-y-2.5">
          <h2 className="px-1 text-sm font-semibold text-[var(--ds-fg)]">
            {t('settings.groupStorage')}
          </h2>
          <div className="shadow-[var(--ds-card-shadow)] flex flex-col justify-between gap-3 rounded-xl bg-[var(--ds-surface)]/55 px-5 py-4 ring-1 ring-inset ring-[var(--ds-hairline)] sm:flex-row sm:items-center">
            <div className="min-w-0">
              <div className="text-sm font-medium text-[var(--ds-fg)]">
                {t('settings.dataDirTitle')}
              </div>
              <p className="mt-1 truncate font-mono-code text-xs text-[var(--ds-fg-3)] selectable">
                {settings.data_dir}
              </p>
            </div>
            {settings.data_dir && (
              <div className="flex shrink-0 items-center gap-1.5 self-start sm:self-center">
                {isTauriRuntime() && (
                  <Button size="xs" variant="secondary" onClick={handleOpenDataDir}>
                    <FolderOpen className="h-3.5 w-3.5" />
                    {t('common.openDir')}
                  </Button>
                )}
                <CopyButton text={settings.data_dir} label={t('settings.copyPath')} />
              </div>
            )}
          </div>
        </section>

        {/* Group 4: Shortcuts */}
        <section className="space-y-2.5">
          <h2 className="px-1 text-sm font-semibold text-[var(--ds-fg)]">
            {t('settings.groupShortcuts')}
          </h2>
          <div className="grid grid-cols-1 gap-2 sm:grid-cols-2">
            {SHORTCUTS.map((sc) => (
              <div
                key={sc.labelKey}
                className="flex items-center justify-between rounded-lg bg-[var(--ds-surface)]/45 px-4 py-2.5 text-sm ring-1 ring-inset ring-[var(--ds-hairline)]"
              >
                <span className="text-[var(--ds-fg-2)]">{t(sc.labelKey)}</span>
                <span className="flex items-center gap-1">
                  {sc.keys.map((k, idx) => (
                    <React.Fragment key={k}>
                      {idx > 0 && <span className="text-2xs text-[var(--ds-fg-3)]">+</span>}
                      <Kbd>{k}</Kbd>
                    </React.Fragment>
                  ))}
                </span>
              </div>
            ))}
          </div>
        </section>

        <footer className="flex items-center justify-between gap-3 px-1 pb-1">
          <span className="font-mono-code text-xs text-[var(--ds-fg-3)]">
            StackDock v{settings.app_version}
          </span>
          <LicenseNotices />
        </footer>
      </div>
    </div>
  );
}

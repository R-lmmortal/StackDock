import { version as appVersion } from '../../package.json';
import type { Toolchain, ToolchainUpsertIn, SecretEntryMeta, SettingsUpdateIn } from '../api';
import { setLocaleSetting, t } from '../i18n';
import { translate } from '../i18n/core';
import { previewState, emitPreview } from './state';
import type { PreviewHandlers } from './state';
import type { ConsoleSettings } from '../api/types';
const consoleSettings: ConsoleSettings = {
  native_console: false,
  log_theme: 'dark',
  log_timestamps: true,
};
export const preferences: PreviewHandlers = {
  list_toolchains() {
    return [...previewState.toolchains];
  },
  detect_toolchains() {
    emitPreview('state-changed');
    return [...previewState.toolchains];
  },
  upsert_toolchain({ args, now }) {
    const input = args?.input as ToolchainUpsertIn;
    const tc: Toolchain = {
      id: input.id || crypto.randomUUID(),
      kind: input.kind,
      name: input.name,
      version: input.version ?? '',
      home_path: input.home_path,
      is_default: input.is_default ?? false,
      created_at: now,
      updated_at: now,
    };
    if (tc.is_default) {
      previewState.toolchains.forEach((t) => {
        if (t.kind === tc.kind) t.is_default = false;
      });
    }
    const idx = previewState.toolchains.findIndex((t) => t.id === tc.id);
    if (idx >= 0) previewState.toolchains[idx] = tc;
    else previewState.toolchains.push(tc);
    emitPreview('state-changed');
    return tc;
  },
  set_default_toolchain({ args }) {
    const id = args?.id as string;
    const target = previewState.toolchains.find((t) => t.id === id);
    if (!target) throw new Error(t('preview.toolchainNotFound'));
    previewState.toolchains.forEach((t) => {
      if (t.kind === target.kind) t.is_default = t.id === id;
    });
    emitPreview('state-changed');
    return { ...target };
  },
  delete_toolchain({ args }) {
    const id = args?.id as string;
    previewState.toolchains = previewState.toolchains.filter((t) => t.id !== id);
    emitPreview('state-changed');
    return undefined;
  },
  list_secrets() {
    return Array.from(previewState.secrets.values()).map((s) => s.meta);
  },
  save_secret({ args, now }) {
    const input = args?.input as { key: string; label?: string; value: string };
    const key = input.key.trim();
    const meta: SecretEntryMeta = {
      key,
      label: input.label?.trim() || key,
      updated_at: now,
      backend: 'os-keyring',
    };
    previewState.secrets.set(key, { meta, value: input.value });
    emitPreview('state-changed');
    return meta;
  },
  reveal_secret({ args }) {
    const key = (args?.key as string)?.trim();
    const found = previewState.secrets.get(key);
    if (!found) throw new Error(t('preview.secretNotFound'));
    return found.value;
  },
  delete_secret({ args }) {
    const key = (args?.key as string)?.trim();
    previewState.secrets.delete(key);
    emitPreview('state-changed');
    return undefined;
  },
  clear_activity_logs() {
    previewState.activity = [];
    emitPreview('state-changed');
    return undefined;
  },
  get_launch_progress() {
    return previewState.launches;
  },
  get_settings() {
    return {
      ...consoleSettings,
      health: previewState.health,
      notifications: previewState.notifications,
      theme: previewState.theme,
      locale: previewState.locale,
      close_to_tray: previewState.close_to_tray,
      auto_start: previewState.auto_start,
      start_minimized: previewState.start_minimized,
      log_buffer_lines: previewState.log_buffer_lines,
      java_default_utf8: previewState.java_default_utf8,
      ...previewState.appearance,
      data_dir: 'C:\\Users\\dev\\AppData\\Local\\venustar\\stackdock\\data',
      app_version: appVersion,
      mcp_executable: null,
      mcp_enabled: false,
      mcp_control: false,
    };
  },
  update_settings({ args, previewCall }) {
    const input = args?.input as SettingsUpdateIn;
    if (input?.log_theme) consoleSettings.log_theme = input.log_theme;
    if (input?.native_console !== undefined) consoleSettings.native_console = input.native_console;
    if (input?.log_timestamps !== undefined) consoleSettings.log_timestamps = input.log_timestamps;
    if (input?.health) previewState.health = input.health;
    if (input?.notifications !== undefined) previewState.notifications = input.notifications;
    if (input?.theme) previewState.theme = input.theme;
    if (input?.locale) {
      previewState.locale = input.locale;
      setLocaleSetting(input.locale);
      const demoProj = previewState.projects.find((p) => p.id === 'proj-mall');
      if (demoProj) {
        const knownNames = [
          translate('zh-CN', 'preview.projectName'),
          translate('en', 'preview.projectName'),
        ];
        const knownNotes = [
          translate('zh-CN', 'preview.projectNotes'),
          translate('en', 'preview.projectNotes'),
        ];
        if (knownNames.includes(demoProj.name)) demoProj.name = t('preview.projectName');
        if (knownNotes.includes(demoProj.notes)) demoProj.notes = t('preview.projectNotes');
      }
      const initAct = previewState.activity.find((a) => a.id === 1);
      if (initAct) initAct.message = t('preview.readyActivity');
    }
    if (input?.close_to_tray !== undefined) previewState.close_to_tray = input.close_to_tray;
    if (input?.auto_start !== undefined) previewState.auto_start = input.auto_start;
    if (input?.start_minimized !== undefined) previewState.start_minimized = input.start_minimized;
    if (input?.log_buffer_lines !== undefined)
      previewState.log_buffer_lines = input.log_buffer_lines;
    if (input?.java_default_utf8 !== undefined)
      previewState.java_default_utf8 = input.java_default_utf8;
    previewState.appearance = {
      ui_font: input?.ui_font ?? previewState.appearance.ui_font,
      code_font: input?.code_font ?? previewState.appearance.code_font,
      ui_font_size: input?.ui_font_size ?? previewState.appearance.ui_font_size,
      log_font_size: input?.log_font_size ?? previewState.appearance.log_font_size,
    };
    emitPreview('state-changed');
    return previewCall('get_settings');
  },
  list_system_fonts() {
    return [
      { family: 'Arial', monospace: false },
      { family: 'Consolas', monospace: true },
      { family: 'Courier New', monospace: true },
      { family: 'Segoe UI', monospace: false },
      { family: '微软雅黑', monospace: false },
    ];
  },
};

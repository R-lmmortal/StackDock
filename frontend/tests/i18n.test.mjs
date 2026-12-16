import { test } from 'node:test';
import assert from 'node:assert/strict';
import { zhCN } from '../src/i18n/zh-CN.ts';
import { en } from '../src/i18n/en.ts';
import {
  normalizeLocaleSetting,
  resolveLocale,
  setLocaleSetting,
  t,
  translate,
} from '../src/i18n/core.ts';

test('zh-CN and en dictionaries have identical key sets and non-empty values', () => {
  const zhKeys = Object.keys(zhCN).sort();
  const enKeys = Object.keys(en).sort();
  assert.deepEqual(enKeys, zhKeys);
  for (const key of zhKeys) {
    assert.ok(zhCN[key].length > 0, `empty zh-CN key: ${key}`);
    assert.ok(en[key].length > 0, `empty en key: ${key}`);
  }
});

test('placeholder tokens match between zh-CN and en translations', () => {
  const extract = (str) => [...str.matchAll(/\{(\w+)\}/g)].map((m) => m[1]).sort();
  for (const key of Object.keys(zhCN)) {
    assert.deepEqual(
      extract(en[key]),
      extract(zhCN[key]),
      `placeholder mismatch on key "${key}"`,
    );
  }
});

test('resolveLocale handles explicit and auto settings cleanly', () => {
  assert.equal(normalizeLocaleSetting('EN-US'), 'en');
  assert.equal(normalizeLocaleSetting('zh_CN'), 'zh-CN');
  assert.equal(normalizeLocaleSetting('auto'), 'auto');
  assert.equal(normalizeLocaleSetting('unknown'), 'auto');

  assert.equal(resolveLocale('en', 'zh-CN'), 'en');
  assert.equal(resolveLocale('zh-CN', 'en-US'), 'zh-CN');
  assert.equal(resolveLocale('auto', 'en-US'), 'en');
  assert.equal(resolveLocale('auto', 'zh-Hans-CN'), 'zh-CN');
});

test('translate and reactive locale switching interpolate parameters cleanly', () => {
  assert.equal(translate('en', 'topbar.stopAll', { count: 3 }), 'Stop All (3)');
  assert.equal(translate('zh-CN', 'topbar.stopAll', { count: 3 }), '停止全部 (3)');

  const prev = setLocaleSetting('en');
  assert.equal(prev, 'en');
  assert.equal(t('nav.dock'), 'Dock');

  setLocaleSetting('zh-CN');
  assert.equal(t('nav.dock'), '服务台');
});

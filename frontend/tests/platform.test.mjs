import { test } from 'node:test';
import assert from 'node:assert/strict';
import { formatShortcut, isMacOS } from '../src/utils/platform.ts';

test('detects macOS and formats platform shortcuts accurately', () => {
  assert.equal(isMacOS({ platform: 'MacIntel' }), true);
  assert.equal(isMacOS({ userAgentData: { platform: 'macOS' } }), true);
  assert.equal(isMacOS({ userAgent: 'Mozilla/5.0 (Macintosh; Intel Mac OS X 10_15_7)' }), true);
  assert.equal(isMacOS({ platform: 'Win32', userAgent: 'Windows NT 10.0' }), false);
  assert.equal(isMacOS({ platform: 'Linux x86_64' }), false);

  assert.equal(formatShortcut('K', true), '⌘K');
  assert.equal(formatShortcut('K', false), 'Ctrl+K');
  assert.equal(formatShortcut('1', true), '⌘1');
  assert.equal(formatShortcut('1', false), 'Ctrl+1');
});

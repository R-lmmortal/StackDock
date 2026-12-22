import { test } from 'node:test';
import assert from 'node:assert/strict';
import { toolchainPlaceholders } from '../src/utils/toolchainPlaceholders.ts';

test('toolchainPlaceholders adapts home, name, and version per kind and OS', () => {
  const macGo = toolchainPlaceholders('go', true);
  assert.equal(macGo.home, '/usr/local/go');
  assert.equal(macGo.name, 'Go 1.24.1');
  assert.equal(macGo.version, '1.24.1');

  const winGo = toolchainPlaceholders('go', false);
  assert.equal(winGo.home, 'C:\\Program Files\\Go');
  assert.equal(winGo.name, 'Go 1.24.1');

  const macJdk = toolchainPlaceholders('jdk', true);
  assert.ok(macJdk.home.endsWith('/Contents/Home'));
  assert.equal(macJdk.name, 'JDK 21 (Temurin)');

  assert.ok(toolchainPlaceholders('adb', true).home.endsWith('/Android/sdk/platform-tools'));
  assert.ok(toolchainPlaceholders('adb', false).home.endsWith('\\Android\\Sdk\\platform-tools'));
  for (const kind of ['jdk', 'maven', 'gradle', 'node', 'python', 'go', 'adb']) {
    const mac = toolchainPlaceholders(kind, true);
    const win = toolchainPlaceholders(kind, false);
    assert.ok(!mac.home.startsWith('/opt/homebrew'), `${kind} macOS home must also exist on Intel Macs`);
    assert.ok(!mac.home.includes('\\'), `${kind} macOS home must not contain backslashes`);
    assert.ok(win.home.includes('\\'), `${kind} Windows home must contain backslashes`);
    assert.ok(mac.name.length > 0 && mac.version.length > 0);
  }
});

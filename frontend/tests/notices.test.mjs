import assert from 'node:assert/strict';
import { readFileSync } from 'node:fs';
import { test } from 'node:test';

const read = path => readFileSync(new URL(path, import.meta.url), 'utf8');

test('发布资源包含许可证正文、依赖版本和可解析的文本索引', () => {
  const notices = read('../dist/THIRD_PARTY_NOTICES.txt');
  assert.equal(notices, read('../public/THIRD_PARTY_NOTICES.txt'));
  const [index] = notices.split('===== [');
  const ids = new Set([...notices.matchAll(/^===== \[(\d+)\] =====$/gm)].map(m => m[1]));
  for (const [, id] of index.matchAll(/\[(\d+)\]/g)) assert.ok(ids.has(id), id);
  for (const name of Object.keys(JSON.parse(read('../package.json')).dependencies)) {
    assert.ok(index.includes('npm ' + name + '@'), name);
  }
  assert.match(index, /Cargo tauri@/);
  assert.match(index, /Cargo selectors@.*MPL-2\.0/);
  assert.match(index, /npm scheduler@/);
  assert.match(notices, /SIL OPEN FONT LICENSE Version 1\.1/);
  assert.match(notices, /Copyright \(c\) 2023 Vercel/);
  assert.match(notices, /Copyright \(c\) Meta Platforms/);
  assert.doesNotMatch(notices, /[A-Z]:[\\/]Users[\\/]/i);
  assert.doesNotMatch(notices, /\/Users\/[^/\s]+\//);
});

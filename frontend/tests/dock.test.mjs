import { test } from 'node:test';
import assert from 'node:assert/strict';
import { splitBounds, treeWidth, matchIndex, countNew } from '../src/pages/dock/layout.ts';

test('拖动分栏在最小窗口仍给详情区留足空间，扩大后恢复用户选择', () => {
  assert.equal(treeWidth(802, 400), 302);
  assert.equal(treeWidth(1200, 400), 400);
  assert.equal(treeWidth(802, 1), splitBounds(802).min);
  assert.equal(treeWidth(802), 260);
  assert.equal(treeWidth(682, 390), 222);
  assert.equal(treeWidth(1450, 5000), 420);
});
const lines = [5, 10, 22].map((seq) => ({ seq }));
test('按序号保持当前匹配项，前后循环，处理空列表和缓冲淘汰', () => {
  assert.equal(matchIndex([], 5), -1);
  assert.equal(matchIndex(lines, null), 2);
  assert.equal(matchIndex(lines, 10), 1);
  assert.equal(matchIndex(lines, 22, 1), 0);
  assert.equal(matchIndex(lines, 5, -1), 2);
  assert.equal(matchIndex(lines, 2), 0);
});
test('暂停时只计算新匹配的行数，淘汰或清空后不出现负数', () => {
  assert.equal(countNew(lines, null), 0);
  assert.equal(countNew(lines, 5), 2);
  assert.equal(countNew(lines, 7), 2);
  assert.equal(countNew(lines, 22), 0);
  assert.equal(countNew(lines, 1), 3);
  assert.equal(countNew([], 22), 0);
});

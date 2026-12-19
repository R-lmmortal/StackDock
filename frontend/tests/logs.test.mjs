import { test } from 'node:test';
import assert from 'node:assert/strict';
import { mergeLogsWithCap } from '../src/utils/logs.ts';

for (const batches of [
  [[1], [2], [3]],
  [[1], [3], [2]],
  [[1], [3, 2], [3, 4]],
]) {
  test('日志批次 ' + JSON.stringify(batches), () => {
    const lines = batches.reduce(
      (prev, batch) =>
        mergeLogsWithCap(
          prev,
          batch.map((seq) => ({ seq })),
          3000,
        ),
      [],
    );
    assert.deepEqual(
      lines.map((l) => l.seq),
      [...new Set(batches.flat())].sort((a, b) => a - b),
    );
  });
}
test('历史与推流重叠、容量与清空水位', () => {
  const entries = (...ids) => ids.map((seq) => ({ seq }));
  assert.deepEqual(mergeLogsWithCap(entries(3, 4), entries(1, 2, 3), 3), entries(2, 3, 4));
  assert.deepEqual(mergeLogsWithCap([], entries(2, 3, 4), 3, 3), entries(4));
  assert.deepEqual(mergeLogsWithCap(entries(1, 2, 3), entries(2, 4, 5), 2, 2), entries(4, 5));
  assert.deepEqual(mergeLogsWithCap(entries(1, 2, 3, 4), [], 2, 1), entries(3, 4));
});

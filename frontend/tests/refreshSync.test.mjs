import { test } from 'node:test';
import assert from 'node:assert/strict';
import {
  createRefreshScheduler,
  mergeRefreshedSnapshots,
  mergeRuntimeSnapshot,
} from '../src/utils/refreshSync.ts';

function makeSnap(id, overrides = {}) {
  return {
    service_id: id,
    status: 'running',
    pid: 1001,
    exit_code: null,
    started_at: '2026-01-01T00:00:00Z',
    detected_urls: [],
    detected_ports: [],
    resolved_jdk: null,
    git_branch: null,
    is_prebuilding: false,
    memory_mb: 120,
    cpu_percent: 2.5,
    process_count: 1,
    stale_kind: null,
    stale_reason: null,
    ...overrides,
  };
}

test('mergeRuntimeSnapshot 保留既有 log_stats，除非进入 starting 状态或新快照自带 log_stats', () => {
  const stats = { total: 42, error_count: 1, warn_count: 3, info_count: 38 };
  const prev = makeSnap('svc-1', { log_stats: stats });

  const runningUpdate = mergeRuntimeSnapshot(prev, makeSnap('svc-1', { status: 'running' }));
  assert.deepEqual(runningUpdate.log_stats, stats);

  const startingUpdate = mergeRuntimeSnapshot(prev, makeSnap('svc-1', { status: 'starting' }));
  assert.equal(startingUpdate.log_stats, undefined);

  const nextStats = { total: 5, error_count: 0, warn_count: 0, info_count: 5 };
  const explicitUpdate = mergeRuntimeSnapshot(
    prev,
    makeSnap('svc-1', { status: 'running', log_stats: nextStats }),
  );
  assert.deepEqual(explicitUpdate.log_stats, nextStats);
});

test('mergeRefreshedSnapshots 在全量/增量刷新时保留 log_stats、叠加并发状态并裁剪已删服务', () => {
  const statsA = { total: 20, error_count: 2, warn_count: 1, info_count: 17 };
  const statsB = { total: 9, error_count: 0, warn_count: 0, info_count: 9 };
  const prev = {
    a: makeSnap('a', { status: 'running', log_stats: statsA }),
    b: makeSnap('b', { status: 'running', log_stats: statsB }),
    deleted: makeSnap('deleted', { status: 'stopped' }),
  };

  // Full refresh returns snapshots without log_stats, while `b` transitioned to crashed mid-flight.
  const fetched = [
    makeSnap('a', { status: 'running', memory_mb: 150 }),
    makeSnap('b', { status: 'running', memory_mb: 80 }),
  ];
  const concurrent = new Map([['b', makeSnap('b', { status: 'crashed', exit_code: 1 })]]);
  const validIds = new Set(['a', 'b']);

  const mergedFull = mergeRefreshedSnapshots(prev, fetched, concurrent, validIds);
  assert.deepEqual(Object.keys(mergedFull).sort(), ['a', 'b']);
  assert.equal(mergedFull.a.memory_mb, 150);
  assert.deepEqual(mergedFull.a.log_stats, statsA);
  assert.equal(mergedFull.b.status, 'crashed');
  assert.equal(mergedFull.b.exit_code, 1);
  assert.deepEqual(mergedFull.b.log_stats, statsB);

  // Partial refresh (fetched = null) preserves prev metrics/log_stats and overlays concurrent status.
  const mergedPartial = mergeRefreshedSnapshots(prev, null, concurrent, validIds);
  assert.deepEqual(Object.keys(mergedPartial).sort(), ['a', 'b']);
  assert.deepEqual(mergedPartial.a.log_stats, statsA);
  assert.equal(mergedPartial.b.status, 'crashed');
  assert.deepEqual(mergedPartial.b.log_stats, statsB);
});

test('createRefreshScheduler 串行执行并合并挂起事件，窄事件不会取消正在进行的宽刷新', async () => {
  const executed = [];
  let releaseFirst;
  const firstGate = new Promise((resolve) => {
    releaseFirst = resolve;
  });

  const scheduler = createRefreshScheduler(async (kinds) => {
    const sorted = [...kinds].sort();
    executed.push(sorted);
    if (executed.length === 1) {
      await firstGate;
    }
  }, 15);

  const firstDone = scheduler.enqueue('all', true);
  // While `all` is in flight, narrow state-changed events arrive.
  void scheduler.enqueue('activity', false);
  void scheduler.enqueue('settings', false);

  assert.deepEqual(executed, [['all']]);
  releaseFirst();
  await firstDone;

  // Both narrow events coalesced into a single follow-up batch AFTER `all` completed.
  assert.deepEqual(executed, [['all'], ['activity', 'settings']]);
  scheduler.dispose();
});

test('createRefreshScheduler 对防抖事件合并并在 dispose 后停止触发', async () => {
  const executed = [];
  const scheduler = createRefreshScheduler(async (kinds) => {
    executed.push([...kinds].sort());
  }, 20);

  void scheduler.enqueue('projects', false);
  void scheduler.enqueue('services', false);
  await new Promise((r) => setTimeout(r, 45));
  assert.deepEqual(executed, [['projects', 'services']]);

  void scheduler.enqueue('toolchains', false);
  scheduler.dispose();
  await new Promise((r) => setTimeout(r, 45));
  assert.deepEqual(executed, [['projects', 'services']]);
});

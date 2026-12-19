import assert from 'node:assert/strict';
import { test } from 'node:test';
import { previewPlan } from '../src/preview/plan.ts';
import { recentHealth, summarizeHealth } from '../src/utils/health.ts';

test('健康统计不把未监听和超时当成快速响应，保留最后 60 次检查', () => {
  const old = Array.from({ length: 60 }, (_, i) => ({
    checked_at: new Date(i * 5000).toISOString(), latency_ms: 0, reason: 'listener',
  }));
  const latest = { checked_at: new Date(300000).toISOString(), reason: null, latency_ms: 18 };
  const samples = recentHealth(old, latest);
  assert.equal(samples.length, 60);
  assert.equal(samples[0], old[1]);
  assert.equal(samples.at(-1), latest);
  assert.equal(recentHealth(samples, latest), samples);
  assert.equal(recentHealth(samples, old[0]), samples);
  assert.equal(summarizeHealth(old).latency, null);
  assert.deepEqual(summarizeHealth([old[0], { reason: 'timeout', latency_ms: 5000 }, latest,
    { reason: null, latency_ms: 10 }]), { total: 4, failed: 2, rate: 50, latency: 14 });
});

test('启动预览按依赖和阶段排序，仅对所选范围检测重复端口', () => {
  const flow = { sets: { dev: ['web'] }, requires: { web: ['api'], api: ['db'] } };
  const rows = ['api', 'web', 'db', 'extra'].map((id, i) => ({
    id, auto_start_order: i, sort_order: i, expected_port: i === 0 ? 3000 : 8000,
  }));
  const plan = previewPlan(rows, flow, 'dev', false, true);
  assert.equal(plan.ordered, true);
  assert.deepEqual(plan.tiers.flat().map((s) => [s.id, s.dependency, s.issues.length]),
    [['db', true, 1], ['api', true, 0], ['web', false, 1]]);
  assert.equal(previewPlan(rows, flow, null, false, false).tiers.flat().length, 4);
  flow.requires.db = ['web'];
  assert.throws(() => previewPlan(rows, flow, 'dev', false, true));
});

import { test } from 'node:test';
import assert from 'node:assert/strict';
import { aggregateLogs, parseVars, searchServices } from '../src/utils/workflows.ts';
const services = [
  { id: 'a', name: 'Gateway', expected_port: 8080, project_id: 'p' },
  { id: 'b', name: 'web' },
];
test('先筛选再归并，高频服务不能挤掉其他来源的错误或 TraceId', () => {
  const logs = {
    a: [{ ts: '01', seq: 1, level: 'error', text: 'TraceId=123' }],
    b: Array.from({ length: 3000 }, (_, i) => ({
      ts: '02',
      seq: i + 1,
      level: 'info',
      text: 'normal',
    })),
  };
  for (const match of [(l) => l.level === 'error', (l) => l.text.includes('TraceId=123')]) {
    const rows = aggregateLogs(services, logs, { limit: 3000, match });
    assert.deepEqual(
      rows.map((l) => l.sourceId),
      ['a'],
    );
  }
});

test('筛选后仍按时间保留最近的匹配项，限定来源生效', () => {
  const logs = {
    a: [{ ts: '02', seq: 1, level: 'warn', text: 'target' }],
    b: [
      { ts: '01', seq: 1, level: 'warn', text: 'target' },
      { ts: '03', seq: 2, level: 'info', text: 'target' },
    ],
  };
  const options = { limit: 1, match: (l) => l.level === 'warn' && l.text.includes('target') };
  assert.deepEqual(
    aggregateLogs(services, logs, options).map((l) => l.sourceId),
    ['a'],
  );
  assert.deepEqual(
    aggregateLogs(services.slice(1), logs, options).map((l) => l.seq),
    [1],
  );
});
test('项目和端口组合检索', () => {
  assert.equal(searchServices(services, 'mall 8080', { p: 'Mall' })[0].id, 'a');
  assert.deepEqual(searchServices(services, '8081', {}), []);
});
test('环境变量保留等号，拒绝重复键', () => {
  assert.equal(parseVars('A=x=y').A, 'x=y');
  assert.throws(() => parseVars('X=a\nx=b'));
  assert.throws(() => parseVars('1BAD=val'));
  assert.throws(() => parseVars('NO_EQUALS_LINE'));
  assert.deepEqual({ ...parseVars('\n  \r\nFOO=bar\r\nEMPTY=\n') }, { FOO: 'bar', EMPTY: '' });
});

test('跨服务 TraceId 追踪按时间序归并多来源日志并支持空查询', () => {
  const logs = {
    a: [
      { ts: '2026-01-01T10:00:01Z', seq: 1, level: 'info', text: 'traceId=abc-999 start' },
      { ts: '2026-01-01T10:00:03Z', seq: 2, level: 'error', text: 'traceId=abc-999 failed' },
    ],
    b: [
      { ts: '2026-01-01T10:00:02Z', seq: 1, level: 'info', text: 'traceId=abc-999 db query' },
      { ts: '2026-01-01T10:00:04Z', seq: 2, level: 'info', text: 'traceId=other' },
    ],
  };
  const traced = aggregateLogs(services, logs, {
    limit: 10,
    match: (l) => l.text.toLowerCase().includes('traceid=abc-999'),
  });
  assert.deepEqual(
    traced.map((l) => [l.sourceId, l.seq]),
    [
      ['a', 1],
      ['b', 1],
      ['a', 2],
    ],
  );
  assert.equal(searchServices(services, '   ', {}).length, 2);
});
test('不同来源相同序号的日志按时间排序且不会合并丢行', () => {
  const logs = {
    a: [{ ts: '2026-01-02', seq: 1, text: 'A' }],
    b: [{ ts: '2026-01-01', seq: 1, text: 'B' }],
  };
  assert.deepEqual(
    aggregateLogs(services, logs, 2).map((l) => l.sourceId),
    ['b', 'a'],
  );
  assert.equal(aggregateLogs(services, logs, 1)[0].text, '[Gateway] A');
});

test('聚合只格式化窗口内的日志，同一时间按序号和服务顺序排列', () => {
  const hidden = {
    ts: '2026-01-01',
    seq: 1,
    get text() {
      throw new Error('读取了窗口外的正文');
    },
  };
  const logs = {
    a: [hidden, { ts: '2026-01-02', seq: 2, text: 'A' }],
    b: [
      { ts: '2026-01-02', seq: 1, text: 'B' },
      { ts: '2026-01-02', seq: 2, text: 'C' },
    ],
  };
  assert.deepEqual(
    aggregateLogs(services, logs, 3).map((l) => l.text),
    ['[web] B', '[Gateway] A', '[web] C'],
  );
});

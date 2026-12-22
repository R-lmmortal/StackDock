import { test } from 'node:test';
import assert from 'node:assert/strict';
import { diagnoseFailure } from '../src/utils/diagnostics.ts';

const log = (text, seq = 1, stream = 'stderr') => ({ text, seq, stream });
test('启动失败按具体原因定位日志，不回传原始内容', () => {
  for (const [text, key] of [
    ['listen EADDRINUSE: address already in use', 'port'],
    ['UnsupportedClassVersionError', 'jdk'],
    ['ModuleNotFoundError: foo', 'python'],
    ['go build acme.dev/shop: open a.out.exe: Operation did not complete successfully because the file contains a virus or potentially unwanted software.', 'antivirus'],
    ['cmd/api/main.go:12:5: undefined: foo', 'go'],
    ['main.go:4:2: no required module provides package github.com/gin-gonic/gin', 'go'],
    ['go: cannot find module providing package example.com/x', 'go'],
    ['listen tcp :8080: bind: Only one usage of each socket address', 'port'],
    ['Error: Cannot find module xyz', 'node'],
    ['Could not resolve dependencies for project', 'build'],
    ['Unable to connect to Redis', 'redis'],
    ['NacosException: client not connected', 'nacos'],
    ['org.postgresql.util.PSQLException', 'database'],
    ['Could not resolve placeholder DB_PASSWORD', 'secret'],
    ['command not found: node', 'tool'],
  ]) {
    const rows = [log('\x1b[31m' + text + '\x1b[0m', 23), log('Connection refused', 24)];
    assert.deepEqual(diagnoseFailure(rows, 'crashed'), { key, seq: 23 });
    assert.equal(diagnoseFailure(rows, 'running'), null);
  }
});
test('不误用上一次启动的日志，不把手动停止当作故障', () => {
  const logs = [log('EADDRINUSE'), log('▶ Start', 2, 'system'), log('unexpected', 3)];
  assert.equal(diagnoseFailure(logs, 'crashed').key, 'unknown');
  assert.equal(diagnoseFailure(logs, 'stopped'), null);
  logs.push(log('✖ 启动失败：缺少凭据 KEY', 4, 'system'));
  assert.deepEqual(diagnoseFailure(logs, 'stopped'), { key: 'secret', seq: 4 });
  assert.deepEqual(
    diagnoseFailure([log('✖ Launch failed: Working directory does not exist', 5, 'system')], 'stopped'),
    { key: 'tool', seq: 5 },
  );
  assert.deepEqual(
    diagnoseFailure([log('OSError: [WinError 10048] Only one usage of each socket address', 6)], 'crashed'),
    { key: 'port', seq: 6 },
  );
});

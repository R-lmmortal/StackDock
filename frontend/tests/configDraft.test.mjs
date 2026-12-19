import { test } from 'node:test';
import assert from 'node:assert/strict';
import {
  configFields,
  configUpdate,
  isDirty,
  refreshDraft,
} from '../src/pages/dock/configDraft.ts';

const service = { name: 'api', jdk_id: '17', expected_port: 8080, env_json: '{"KEY":"one"}' };
const base = configFields(service);

test('保存前校验不完整的环境变量和端口，失败时不改动草稿', () => {
  const draft = {
    ...base,
    rootDir: '.',
    workingDir: '.',
    command: 'run',
    moduleName: '',
    preCommand: '',
    jvmArgs: '',
    springProfile: '',
    kind: 'java_maven',
  };
  assert.equal(configUpdate(draft).jdk_id, '17');
  assert.equal(configUpdate({ ...draft, expectedPort: '' }).expected_port, null);
  assert.throws(() => configUpdate({ ...draft, expectedPort: '8080abc' }));
  assert.throws(() => configUpdate({ ...draft, envRows: [{ key: '', value: 'keep' }] }));
  assert.throws(() => configUpdate({ ...draft, envRows: [...base.envRows, ...base.envRows] }));
  assert.equal(draft.envRows[0].value, 'one');
});

test('相同内容刷新不产生未保存标记，恢复原值后清除标记', () => {
  const draft = configFields({ ...service });
  assert.equal(isDirty(base, draft), false);
  assert.equal(isDirty(base, { ...draft, expectedPort: '' }), true);
  assert.equal(isDirty(base, { ...draft, envRows: [{ ...draft.envRows[0], id: 9 }] }), false);
});

test('刷新保留已编辑字段，合并其他字段，保存结果可成为新基线', () => {
  const edit = { ...base, name: 'local', envRows: [{ id: 1, key: 'KEY', value: 'two' }] };
  const incoming = configFields({ ...service, jdk_id: '21', name: 'remote' });
  const merged = refreshDraft(base, edit, incoming);
  assert.equal(merged.name, 'local');
  assert.equal(merged.jdkId, '21');
  assert.equal(merged.envRows[0].value, 'two');
  assert.equal(isDirty(incoming, merged), true);
  assert.equal(isDirty(merged, refreshDraft(incoming, merged, merged)), false);
});

test('损坏的 env_json 安全降级为空列表，非 Java 类型自动清空 jdk_id 并回退工作目录', () => {
  const broken = configFields({ ...service, env_json: '{bad json', kind: 'node' });
  assert.deepEqual(broken.envRows, []);
  const updated = configUpdate({
    ...broken,
    rootDir: ' /app/web ',
    workingDir: '   ',
    command: ' pnpm dev ',
    moduleName: '',
    preCommand: '',
    jvmArgs: '',
    springProfile: '',
    expectedPort: '5173',
    autoStartOrder: '2',
    autoBuildBeforeStart: false,
    envRows: [{ id: 1, key: '', value: '' }, { id: 2, key: 'NODE_ENV', value: 'development' }],
  });
  assert.equal(updated.jdk_id, null);
  assert.equal(updated.working_dir, '/app/web');
  assert.equal(updated.expected_port, 5173);
  assert.equal(updated.auto_start_order, 2);
  assert.equal(updated.env_json, '{"NODE_ENV":"development"}');
});

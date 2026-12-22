import { test } from 'node:test';
import assert from 'node:assert/strict';
import {
  chosenRuntime,
  inheritedRuntime,
  runtimeBadge,
  toolchainOptions,
} from '../src/utils/runtimes.ts';
import { configFields, configUpdate } from '../src/pages/dock/configDraft.ts';

const tool = (id, kind, name, version, extra = {}) => ({
  id,
  kind,
  name,
  version,
  home_path: `/tools/${id}`,
  is_default: false,
  ...extra,
});
const tools = [
  tool('py', 'python', 'Python 3.12.7', '3.12.7', { is_default: true }),
  tool('shop', 'python', 'Python 3.11.9 (Conda: shop)', '3.11.9'),
  tool('n20', 'node', 'Node.js v20.18.0', '20.18.0', { is_default: true }),
  tool('n18', 'node', 'Node.js v18.20.4', '18.20.4'),
];

test('版本标签：conda 环境显示环境名，其余显示短版本号', () => {
  assert.equal(runtimeBadge(tools[1]), 'shop');
  assert.equal(runtimeBadge(tools[0]), 'Python 3.12');
  assert.equal(runtimeBadge(tools[2]), 'Node 20');
  assert.equal(runtimeBadge(tool('go', 'go', 'Go 1.23.4', '1.23.4')), 'Go 1.23');
  assert.equal(runtimeBadge(tool('x', 'python', 'Mine', '')), 'Mine');
});

test('项目默认优先于全局默认，类型不符的选择不生效', () => {
  assert.equal(inheritedRuntime('node', undefined, tools).tc.id, 'n20');
  const project = { default_node_id: 'n18', default_python_id: 'n18' };
  assert.deepEqual(
    [inheritedRuntime('node', project, tools).tc.id, inheritedRuntime('node', project, tools).source],
    ['n18', 'project'],
  );
  assert.equal(inheritedRuntime('python', project, tools).tc.id, 'py');
  assert.equal(inheritedRuntime('go', project, tools), null);
});

test('服务行只显示确定在用的版本，项目默认 Python 可能被 .venv 取代，因此不显示', () => {
  const project = { default_node_id: 'n18', default_python_id: 'shop' };
  const row = (kind, runtime_id) => chosenRuntime({ kind, runtime_id }, project, tools);
  assert.deepEqual(row('python', 'shop'), {
    badge: 'shop',
    name: 'Python 3.11.9 (Conda: shop)',
    own: true,
  });
  assert.equal(row('python', null), null);
  assert.equal(row('node', null).badge, 'Node 18');
  assert.equal(row('java_maven', 'shop'), null);
});

test('重名的环境用路径区分', () => {
  const twins = [
    tool('a', 'python', 'Python 3.11.9 (Conda: dev)', '3.11.9'),
    tool('b', 'python', 'Python 3.11.9 (Conda: dev)', '3.11.9'),
  ];
  assert.deepEqual(
    toolchainOptions([...twins, tools[0]]).map((o) => o.label),
    [
      'Python 3.11.9 (Conda: dev) · /tools/a',
      'Python 3.11.9 (Conda: dev) · /tools/b',
      'Python 3.12.7',
    ],
  );
});

test('保存配置时带上所选环境，改成 Java 后清空', () => {
  const service = {
    name: 'api',
    kind: 'python',
    root_dir: '/app',
    working_dir: '/app',
    module_name: '',
    command: 'python app.py',
    pre_command: '',
    jvm_args: '',
    spring_profile: '',
    env_json: '{}',
    runtime_id: 'shop',
  };
  const draft = configFields(service);
  assert.equal(configUpdate(draft).runtime_id, 'shop');
  assert.equal(configUpdate({ ...draft, runtimeId: '' }).runtime_id, null);
  assert.equal(configUpdate({ ...draft, kind: 'java_maven' }).runtime_id, null);
});

import { test } from 'node:test';
import assert from 'node:assert/strict';
import { sameBranches, serviceBranch, sharedBranch } from '../src/utils/branches.ts';

const snap = (status, git_branch) => ({ status, git_branch });

test('运行中显示启动时的分支，目录切换后同时给出当前分支', () => {
  const branches = { api: 'feature/pay' };
  assert.deepEqual(serviceBranch('api', snap('running', 'main'), branches), {
    name: 'main',
    current: 'feature/pay',
  });
  assert.deepEqual(serviceBranch('api', snap('running', 'feature/pay'), branches), {
    name: 'feature/pay',
    current: null,
  });
});

test('未运行时忽略上次启动的分支，目录不在 Git 仓库时不显示', () => {
  const now = { name: 'dev', current: null };
  assert.deepEqual(serviceBranch('api', snap('stopped', 'main'), { api: 'dev' }), now);
  assert.deepEqual(serviceBranch('api', snap('crashed', 'main'), { api: 'dev' }), now);
  assert.deepEqual(serviceBranch('api', undefined, { api: 'dev' }), now);
  assert.equal(serviceBranch('api', snap('running', null), {}), null);
});

test('项目内分支一致才合并显示，仓库外的服务不影响判断', () => {
  assert.equal(sharedBranch(['a', 'b', 'x'], { a: 'main', b: 'main' }), 'main');
  assert.equal(sharedBranch(['a', 'b'], { a: 'main', b: 'dev' }), null);
  assert.equal(sharedBranch(['x'], {}), null);
});

test('分支没有变化时可以跳过界面更新', () => {
  assert.equal(sameBranches({ a: 'main' }, { a: 'main' }), true);
  assert.equal(sameBranches({ a: 'main' }, { a: 'dev' }), false);
  assert.equal(sameBranches({ a: 'main' }, { b: 'main' }), false);
  assert.equal(sameBranches({}, { a: 'main' }), false);
});

import assert from 'node:assert/strict';
import { access, mkdtemp, rm } from 'node:fs/promises';
import { join } from 'node:path';
import { performance } from 'node:perf_hooks';
import test from 'node:test';
import { admitWindowsCache } from './cache-windows.mjs';

test('admits a new cache under the local Windows user profile', {
  skip: process.platform !== 'win32' && 'Requires native Windows ACLs.',
}, async t => {
  const fixture = await mkdtemp(join(process.env.LOCALAPPDATA, 'projectatlas-npm-'));
  t.after(() => rm(fixture, { recursive: true, force: true }));
  const root = join(fixture, 'appdata', 'projectatlas-npm');

  let blocked;
  const started = performance.now();
  try {
    blocked = await admitWindowsCache(root, 'test-cache-generation', process.env);
  } catch (error) {
    const processStatus = [error.code, error.signal, error.killed && 'killed'].filter(Boolean).join(' ');
    const elapsed = Math.round(performance.now() - started);
    const detail = processStatus
      ? error.stderr?.trim() || error.stdout?.trim() || 'no subprocess diagnostic output'
      : `${error.name}: ${error.message}`;
    assert.fail(`Windows cache admission failed after ${elapsed} ms${processStatus ? ` (${processStatus})` : ''}: ${detail.slice(0, 2048)}`);
  }
  assert.deepEqual(blocked, new Set());
  await access(root);
});

import assert from 'node:assert/strict';
import { access, copyFile, mkdir, mkdtemp, readFile, rm, writeFile } from 'node:fs/promises';
import { join } from 'node:path';
import { performance } from 'node:perf_hooks';
import test from 'node:test';
import { pathToFileURL } from 'node:url';
import { admitWindowsCache } from './cache-windows.mjs';

function failureDetail(error) {
  const status = [error.code, error.signal, error.killed && 'killed'].filter(Boolean).join(' ');
  const detail = status
    ? error.stderr?.trim() || error.stdout?.trim() || 'no subprocess diagnostic output'
    : `${error.name}: ${error.message}`;
  return `${status ? `(${status}) ` : ''}${detail.slice(0, 2048)}`;
}

async function traceAdmission(fixture) {
  const traceDirectory = join(fixture, 'trace');
  await mkdir(traceDirectory);
  const launcher = join(traceDirectory, 'cache-windows.mjs');
  await copyFile(new URL('./cache-windows.mjs', import.meta.url), launcher);
  let script = await readFile(new URL('./admit-windows-cache.ps1', import.meta.url), 'utf8');
  for (const [anchor, phase] of [
    ['$ErrorActionPreference', 'script started'],
    ['$requestedRoot =', 'request path validation'],
    ['$drive =', 'drive format and type'],
    ['[Console]::Out.WriteLine($drive.Name)', 'physical drive request'],
    ['if ([Console]::In.ReadLine()', 'wait for physical drive proof'],
    ['$user =', 'Windows identity'],
    ['$ownedDirectory =', 'private ACL construction'],
    ['$chain =', 'parent path enumeration'],
    ['while ($chain.Count', 'parent ACL validation and directory creation'],
    ['$blocked =', 'cache slot validation'],
    ["[Console]::Out.WriteLine('['", 'result serialization'],
  ]) {
    assert.equal(script.split(anchor).length, 2, `Invalid Windows admission trace point: ${phase}`);
    script = script.replace(anchor, `[Console]::Error.WriteLine('Phase: ${phase}')\n${anchor}`);
  }
  await writeFile(join(traceDirectory, 'admit-windows-cache.ps1'), script);
  const { admitWindowsCache: tracedAdmission } = await import(pathToFileURL(launcher));
  try {
    await tracedAdmission(join(fixture, 'trace-appdata', 'projectatlas-npm'), 'test-cache-generation', process.env);
    return 'The traced attempt returned successfully.';
  } catch (error) {
    return failureDetail(error);
  }
}

test('admits a new cache under the local Windows user profile', {
  skip: process.platform !== 'win32' && 'Requires native Windows ACLs.',
}, async t => {
  const fixture = await mkdtemp(join(process.env.LOCALAPPDATA, 'projectatlas-npm-'));
  t.after(() => rm(fixture, { recursive: true, force: true }));
  const root = join(fixture, "appdata [qa] O'Neil", 'projectatlas-npm');
  const key = 'test-cache-generation';

  let blocked;
  const started = performance.now();
  try {
    blocked = await admitWindowsCache(root, key, process.env);
  } catch (error) {
    const elapsed = Math.round(performance.now() - started);
    const trace = await traceAdmission(fixture);
    assert.fail(`Windows cache admission failed after ${elapsed} ms: ${failureDetail(error)}\nTraced retry: ${trace}`);
  }
  assert.deepEqual(blocked, new Set());
  await access(root);

  // Existing files in directory slots are rejected and left available for inspection.
  const occupiedSlots = [join(root, key), join(root, `${key}.repair-7`)];
  for (const slot of occupiedSlots) {
    await writeFile(slot, 'occupied', { flag: 'wx' });
  }
  assert.deepEqual(await admitWindowsCache(root, key, process.env), new Set([0, 7]));
  for (const slot of occupiedSlots) {
    assert.equal(await readFile(slot, 'utf8'), 'occupied');
  }

  for (const component of ['ambiguous.', 'ambiguous ']) {
    await assert.rejects(
      admitWindowsCache(join(fixture, component, 'projectatlas-npm'), key, process.env),
      /requires unambiguous directory names/,
    );
    await assert.rejects(access(join(fixture, 'ambiguous')), { code: 'ENOENT' });
  }
});

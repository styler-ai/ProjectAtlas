import assert from 'node:assert/strict';
import { mkdtemp, readFile, rm, stat, writeFile } from 'node:fs/promises';
import { tmpdir } from 'node:os';
import { join } from 'node:path';
import test from 'node:test';
import { acquireArchive } from './acquire.mjs';

const bytes = Buffer.from('local archive fixture');
const asset = { archiveBytes: bytes.length, url: 'https://example.invalid/' };

async function workspace(t) {
  const root = await mkdtemp(join(tmpdir(), 'projectatlas-npm-acquire-'));
  t.after(() => rm(root, { recursive: true, force: true }));
  return root;
}

test('copies the explicitly supplied archive during offline materialization', async t => {
  const root = await workspace(t);
  const input = join(root, 'provided.tar.gz');
  const output = join(root, 'staged.tar.gz');
  await writeFile(input, bytes);
  await acquireArchive(asset, output, { localArchive: input, env: { npm_config_offline: 'true' } });
  assert.deepEqual(await readFile(output), bytes);
});

test('refuses an offline cache miss without opening a download', async t => {
  const root = await workspace(t);
  const output = join(root, 'staged.tar.gz');
  await assert.rejects(acquireArchive(asset, output, { env: { PROJECTATLAS_NPM_OFFLINE: '1' } }), {
    code: 'offline_cache_miss',
  });
  await assert.rejects(stat(output), { code: 'ENOENT' });
});

test('refuses a local copy with the wrong size before staging', async t => {
  const root = await workspace(t);
  const input = join(root, 'provided.tar.gz');
  const output = join(root, 'staged.tar.gz');
  await writeFile(input, Buffer.concat([bytes, bytes]));
  await assert.rejects(acquireArchive(asset, output, { localArchive: input, env: {} }), {
    code: 'asset_integrity_mismatch',
  });
  await assert.rejects(stat(output), { code: 'ENOENT' });
});

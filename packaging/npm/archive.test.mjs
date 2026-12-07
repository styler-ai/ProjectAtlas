import assert from 'node:assert/strict';
import { createHash } from 'node:crypto';
import { mkdir, mkdtemp, readFile, rm, stat, writeFile } from 'node:fs/promises';
import { tmpdir } from 'node:os';
import { join } from 'node:path';
import test from 'node:test';
import { create } from 'tar';
import { extractExecutable } from './archive.mjs';

const executable = Buffer.from('native executable fixture\n');
const zip = Buffer.from(
  // One deflated file named projectatlas.exe, with a regular Unix file mode.
  'UEsDBBQAAAAIAAAAIQAeJ2UtHAAAABoAAAAQAAAAcHJvamVjdGF0bGFzLmV4ZctLLMksS1VIrUhNLi1JTMpJVUjLrCgpLUrlAgBQSwECFAMUAAAACAAAACEAHidlLRwAAAAaAAAAEAAAAAAAAAAAAAAA7YEAAAAAcHJvamVjdGF0bGFzLmV4ZVBLBQYAAAAAAQABAD4AAABKAAAAAAA=',
  'base64',
);

function digest(bytes) {
  return createHash('sha256').update(bytes).digest('hex');
}

async function workspace(t) {
  const root = await mkdtemp(join(tmpdir(), 'projectatlas-npm-archive-'));
  t.after(() => rm(root, { recursive: true, force: true }));
  return root;
}

function asset(archive, archiveFormat, executableMember) {
  return {
    archiveFormat,
    executableMember,
    archiveBytes: archive.length,
    archiveSha256: digest(archive),
    executableBytes: executable.length,
    executableSha256: digest(executable),
  };
}

async function createTar(root, members) {
  await mkdir(join(root, 'projectatlas'));
  await writeFile(join(root, 'projectatlas', 'projectatlas'), executable);
  const path = join(root, 'fixture.tar.gz');
  await create({ cwd: root, file: path, gzip: true }, members);
  return path;
}

test('extracts the verified native member from a POSIX archive', async t => {
  const root = await workspace(t);
  const member = 'projectatlas/projectatlas';
  const archive = await createTar(root, [member]);
  const destination = join(root, 'selected-executable');
  await extractExecutable(archive, destination, asset(await readFile(archive), 'tar.gz', member));
  assert.deepEqual(await readFile(destination), executable);
});

test('extracts the verified native member from a Windows archive', async t => {
  const root = await workspace(t);
  const archive = join(root, 'fixture.zip');
  const destination = join(root, 'selected.exe');
  await writeFile(archive, zip);
  await extractExecutable(archive, destination, asset(zip, 'zip', 'projectatlas.exe'));
  assert.deepEqual(await readFile(destination), executable);
});

test('stops at a digest mismatch before publishing an executable', async t => {
  const root = await workspace(t);
  const archive = join(root, 'fixture.zip');
  const destination = join(root, 'selected.exe');
  const wrongDigest = { ...asset(zip, 'zip', 'projectatlas.exe'), archiveSha256: '0'.repeat(64) };
  await writeFile(archive, zip);
  await assert.rejects(extractExecutable(archive, destination, wrongDigest), {
    code: 'asset_integrity_mismatch',
  });
  await assert.rejects(stat(destination), { code: 'ENOENT' });
});

test('rejects duplicate executable members in a verified archive', async t => {
  const root = await workspace(t);
  const member = 'projectatlas/projectatlas';
  const archive = await createTar(root, [member, member]);
  const destination = join(root, 'selected-executable');
  await assert.rejects(extractExecutable(archive, destination, asset(await readFile(archive), 'tar.gz', member)), {
    code: 'asset_integrity_mismatch',
  });
});

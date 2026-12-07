import assert from 'node:assert/strict';
import { execFile } from 'node:child_process';
import { createHash } from 'node:crypto';
import { access, chmod, mkdir, mkdtemp, readFile, realpath, rm, symlink, utimes, writeFile } from 'node:fs/promises';
import { tmpdir } from 'node:os';
import { dirname, join, relative } from 'node:path';
import { setTimeout as delay } from 'node:timers/promises';
import { promisify } from 'node:util';
import test from 'node:test';
import { create } from 'tar';

const execFileAsync = promisify(execFile);
const fixture = `#!/bin/sh
printf '%s\n' '{"project":"ProjectAtlas","version":"0.6.0-rc1"}'
`;

function digest(bytes) {
  return createHash('sha256').update(bytes).digest('hex');
}

async function workspace(t) {
  const root = await mkdtemp(join(tmpdir(), 'projectatlas-npm-cache-'));
  t.after(() => rm(root, { force: true, recursive: true }));
  const executableMember = 'projectatlas/projectatlas';
  await mkdir(join(root, 'projectatlas'));
  await writeFile(join(root, executableMember), fixture);
  const archiveName = 'fixture.tar.gz';
  const archivePath = join(root, archiveName);
  await create({ cwd: root, file: archivePath, gzip: true }, [executableMember]);
  const archive = await readFile(archivePath);
  const asset = {
    target: 'fixture-posix',
    version: '0.6.0-rc1',
    sourceRevision: '0'.repeat(40),
    archiveFormat: 'tar.gz',
    archiveName,
    executableMember,
    executableBytes: Buffer.byteLength(fixture),
    executableSha256: digest(fixture),
    archiveBytes: archive.length,
    archiveSha256: digest(archive),
  };
  const env = { ...process.env, HOME: root, XDG_CACHE_HOME: root, PROJECTATLAS_NPM_OFFLINE: '1' };
  const moduleUrl = new URL('./cache.mjs', import.meta.url).href;
  const script = `
    import fs from 'node:fs/promises';
    import { syncBuiltinESMExports } from 'node:module';
    import { setTimeout as delay } from 'node:timers/promises';
    if (process.env.FIXTURE_GATE) {
      const mkdir = fs.mkdir;
      fs.mkdir = async (path, ...args) => {
        if (path.endsWith('.repair-1')) {
          const gate = process.env.FIXTURE_GATE;
          await fs.writeFile(gate + '.ready', path);
          while (true) {
            try { await fs.access(gate); break; }
            catch (error) { if (error.code !== 'ENOENT') throw error; }
            await delay(20);
          }
        }
        return mkdir(path, ...args);
      };
      syncBuiltinESMExports();
    }
    const { materializeNative } = await import(${JSON.stringify(moduleUrl)});
    console.log(await materializeNative(JSON.parse(process.argv[1])));`;
  async function materialize(extraEnv = {}) {
    const { stdout } = await execFileAsync(process.execPath, ['--input-type=module', '-e', script, JSON.stringify(asset)], {
      timeout: 14_000,
      env: { ...env, PROJECTATLAS_NPM_ARCHIVE: archivePath, ...extraEnv },
    });
    return stdout.trimEnd();
  }
  return { root, materialize };
}

async function waitForReservation(gate) {
  for (let attempt = 0; ; attempt += 1) {
    try {
      return await readFile(`${gate}.ready`, 'utf8');
    } catch (error) {
      if (error.code !== 'ENOENT' || attempt >= 150) throw error;
      await delay(20);
    }
  }
}

test('recovers damaged and interrupted slots without changing their existing contents', {
  skip: process.platform === 'win32' && 'This fixture uses a POSIX executable.',
}, async t => {
  const { materialize } = await workspace(t);
  const initial = await materialize();
  const receipt = join(dirname(initial), 'receipt.json');
  await writeFile(receipt, 'unrecognized receipt');
  const recovered = await materialize();
  assert.notEqual(recovered, initial);
  assert.equal(await readFile(receipt, 'utf8'), 'unrecognized receipt');
  await rm(recovered);

  const next = await materialize();
  assert.notEqual(next, recovered);
  assert.equal(await readFile(next, 'utf8'), fixture);
  assert.equal(await materialize({ PROJECTATLAS_NPM_ARCHIVE: '' }), next);
});

test('rejects a private-looking POSIX cache below a shared non-sticky ancestor', {
  skip: process.platform === 'win32' && 'This fixture uses POSIX directory modes.',
}, async t => {
  const { root, materialize } = await workspace(t);
  const shared = join(root, 'shared');
  await mkdir(shared);
  await chmod(shared, 0o777);
  const chosen = join(shared, 'selected');
  await assert.rejects(materialize({ HOME: chosen, XDG_CACHE_HOME: chosen }),
    /unsafe_cache_directory|private location controlled by the current user/);
  await assert.rejects(access(chosen), { code: 'ENOENT' });
});

test('accepts a trusted symlink to a private absolute POSIX cache base', {
  skip: process.platform === 'win32' && 'This fixture uses POSIX directory modes.',
}, async t => {
  const { root, materialize } = await workspace(t);
  const target = join(root, 'private destination');
  const selector = join(root, 'cache alias');
  await mkdir(target, { mode: 0o700 });
  await symlink(target, selector, 'dir');
  const resolved = await materialize({ HOME: selector, XDG_CACHE_HOME: selector });
  assert.equal(relative(await realpath(target), resolved).startsWith('..'), false);
  assert.equal(await readFile(resolved, 'utf8'), fixture);
});

test('repairs a digest-matching executable with a shared POSIX write mode', {
  skip: process.platform === 'win32' && 'This fixture uses POSIX executable permissions.',
}, async t => {
  const { materialize } = await workspace(t);
  const initial = await materialize();
  await chmod(initial, 0o777);
  const repaired = await materialize();
  assert.notEqual(repaired, initial);
  assert.equal(await readFile(initial, 'utf8'), fixture);
  assert.equal(await readFile(repaired, 'utf8'), fixture);
});

test('an expired writer resuming during repair preserves the succeeding writer’s executable', {
  skip: process.platform === 'win32' && 'This fixture uses a POSIX executable.',
}, async t => {
  const { root, materialize } = await workspace(t);
  const initial = await materialize();
  await writeFile(initial, 'invalid executable');
  const firstGate = join(root, 'first reservation');
  const secondGate = join(root, 'second reservation');
  const first = materialize({ FIXTURE_GATE: firstGate });
  const firstOutcome = first.then(path => ({ path }), error => ({ error }));
  let secondOutcome;
  try {
    const firstReservation = await waitForReservation(firstGate);
    // Both processes have observed the same empty slot when they are released
    // to race for mkdir. Only reservation and no-clobber publication can win.
    const expired = new Date(Date.now() - 150_000);
    await utimes(`${dirname(initial)}.lock`, expired, expired);
    const second = materialize({ FIXTURE_GATE: secondGate });
    secondOutcome = second.then(path => ({ path }), error => ({ error }));
    assert.equal(await waitForReservation(secondGate), firstReservation);
    await assert.rejects(access(firstReservation), { code: 'ENOENT' });
    await writeFile(secondGate, 'release');
    const { path: successor, error: successorError } = await secondOutcome;
    assert.ifError(successorError);
    assert.notEqual(successor, initial);
    await writeFile(firstGate, 'release');

    const outcome = await firstOutcome;
    if (outcome.path) assert.equal(outcome.path, successor);
    else assert.match(outcome.error.stderr, /E?COMPROMISED|lock has been compromised/i);
    assert.equal(await readFile(initial, 'utf8'), 'invalid executable');
    assert.equal(await readFile(successor, 'utf8'), fixture);
    assert.equal(await materialize({ PROJECTATLAS_NPM_ARCHIVE: '' }), successor);
  } finally {
    await writeFile(firstGate, 'release');
    await writeFile(secondGate, 'release');
    await firstOutcome;
    await secondOutcome;
  }
});

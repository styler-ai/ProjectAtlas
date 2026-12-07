import assert from 'node:assert/strict';
import { execFile } from 'node:child_process';
import { realpath as nativePath } from 'node:fs';
import { access, copyFile, mkdir, mkdtemp, readFile, rm, writeFile } from 'node:fs/promises';
import { join } from 'node:path';
import { performance } from 'node:perf_hooks';
import test from 'node:test';
import { pathToFileURL } from 'node:url';
import { promisify } from 'node:util';
import { admitWindowsCache, windowsPowerShellContext } from './cache-windows.mjs';

const runFile = promisify(execFile);
const realpathNative = promisify(nativePath.native);
const nativeWindowsOnly = process.platform !== 'win32' && 'Requires native Windows ACLs.';

async function grantWeakerWrite(directory, inheritOnly) {
  const script = `
$ErrorActionPreference = 'Stop'
$root = $env:PROJECTATLAS_TEST_ACL_ROOT
$security = [IO.Directory]::GetAccessControl($root)
$inheritance = [Security.AccessControl.InheritanceFlags]::None
$propagation = [Security.AccessControl.PropagationFlags]::None
if ($env:PROJECTATLAS_TEST_INHERIT_ONLY -ceq 'true') {
    $inheritance = [Security.AccessControl.InheritanceFlags]::ContainerInherit
    $propagation = [Security.AccessControl.PropagationFlags]::InheritOnly
}
$rule = [Security.AccessControl.FileSystemAccessRule]::new(
    [Security.Principal.SecurityIdentifier]::new('S-1-1-0'),
    [Security.AccessControl.FileSystemRights]::Modify,
    $inheritance,
    $propagation,
    [Security.AccessControl.AccessControlType]::Allow
)
$security.AddAccessRule($rule)
[IO.Directory]::SetAccessControl($root, $security)
`;
  const { executable, cwd, env } = await windowsPowerShellContext();
  await runFile(executable,
    ['-NoLogo', '-NoProfile', '-NonInteractive', '-EncodedCommand', Buffer.from(script, 'utf16le').toString('base64')],
    {
      cwd,
      windowsHide: true,
      timeout: 15_000,
      maxBuffer: 8 * 1024,
      env: {
        ...env,
        PROJECTATLAS_TEST_ACL_ROOT: directory,
        PROJECTATLAS_TEST_INHERIT_ONLY: String(inheritOnly),
      },
    });
}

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
    await tracedAdmission(join(fixture, 'trace-appdata', 'projectatlas-npm'), 'test-cache-generation');
    return 'The traced attempt returned successfully.';
  } catch (error) {
    return failureDetail(error);
  }
}

test('admits a new cache under the local Windows user profile', {
  skip: nativeWindowsOnly,
}, async t => {
  const fixture = await mkdtemp(join(process.env.LOCALAPPDATA, 'projectatlas-npm-'));
  t.after(() => rm(fixture, { recursive: true, force: true }));
  const root = join(fixture, "appdata [qa] O'Neil", 'projectatlas-npm');
  const key = 'test-cache-generation';

  let blocked;
  const started = performance.now();
  try {
    blocked = await admitWindowsCache(root, key);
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
  assert.deepEqual(await admitWindowsCache(root, key), new Set([0, 7]));
  for (const slot of occupiedSlots) {
    assert.equal(await readFile(slot, 'utf8'), 'occupied');
  }

  for (const component of ['ambiguous.', 'ambiguous ']) {
    await assert.rejects(
      admitWindowsCache(join(fixture, component, 'projectatlas-npm'), key),
      /requires unambiguous directory names/,
    );
    await assert.rejects(access(join(fixture, 'ambiguous')), { code: 'ENOENT' });
  }
});

test('distinguishes inherited-only permissions from a grant on the cache ancestor', {
  skip: nativeWindowsOnly,
}, async t => {
  const fixture = await mkdtemp(join(process.env.LOCALAPPDATA, 'projectatlas-npm-acl-'));
  t.after(() => rm(fixture, { recursive: true, force: true }));
  const inherited = join(fixture, 'children-only');
  const direct = join(fixture, 'direct-grant');
  await mkdir(inherited);
  await mkdir(direct);
  await grantWeakerWrite(inherited, true);
  await grantWeakerWrite(direct, false);

  const admitted = join(inherited, 'projectatlas-npm');
  assert.deepEqual(await admitWindowsCache(admitted, 'generation'), new Set());
  await access(admitted);

  const refused = join(direct, 'projectatlas-npm');
  await assert.rejects(admitWindowsCache(refused, 'generation'),
    /A weaker principal can change the Windows npm cache path/);
  await assert.rejects(access(refused), { code: 'ENOENT' });
});

test('uses the OS-defined System32 location independently of SystemRoot in the environment', {
  skip: nativeWindowsOnly,
}, async t => {
  const originalSystemRoot = process.env.SystemRoot;
  const system = await realpathNative(join(originalSystemRoot, 'System32'));
  const fixture = await mkdtemp(join(process.env.LOCALAPPDATA, 'projectatlas-npm-system-'));
  t.after(() => rm(fixture, { recursive: true, force: true }));
  try {
    process.env.SystemRoot = join(fixture, 'missing-system-root');
    const context = await windowsPowerShellContext();
    assert.equal(context.cwd.toUpperCase(), system.toUpperCase());
    assert.equal(context.executable.toUpperCase(),
      join(system, 'WindowsPowerShell', 'v1.0', 'powershell.exe').toUpperCase());
    const root = join(fixture, 'projectatlas-npm');
    assert.deepEqual(await admitWindowsCache(root, 'generation'), new Set());
    await access(root);
  } finally {
    process.env.SystemRoot = originalSystemRoot;
  }
});

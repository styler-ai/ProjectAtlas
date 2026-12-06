import { execFile } from 'node:child_process';
import { link, lstat, mkdir, mkdtemp, readFile, rm, writeFile } from 'node:fs/promises';
import { homedir } from 'node:os';
import { isAbsolute, join } from 'node:path';
import { promisify } from 'node:util';
import lockfile from 'proper-lockfile';
import { acquireArchive } from './acquire.mjs';
import { extractExecutable, verifyFile } from './archive.mjs';

const execFileAsync = promisify(execFile);
const lockStaleMs = 120_000;
const acquisitionTimeoutMs = 300_000;
const runtimeProofTimeoutMs = 10_000;
const maxGenerations = 32;

function cacheError(code, message) {
  return Object.assign(new Error(message), { code });
}

function cacheDirectory(env) {
  const home = homedir();
  let base;
  switch (process.platform) {
    case 'win32':
      base = env.LOCALAPPDATA || join(home, 'AppData', 'Local');
      break;
    case 'darwin':
      base = join(home, 'Library', 'Caches');
      break;
    default:
      base = isAbsolute(env.XDG_CACHE_HOME || '') ? env.XDG_CACHE_HOME : join(home, '.cache');
  }
  if (!isAbsolute(base)) {
    throw cacheError('invalid_cache_directory', 'The ProjectAtlas cache base must be an absolute path.');
  }
  return join(base, 'projectatlas-npm');
}

async function optionalStat(path) {
  try {
    return await lstat(path);
  } catch (error) {
    if (error.code === 'ENOENT') return undefined;
    throw error;
  }
}

function privateDirectory(stat) {
  return stat?.isDirectory() && (!process.getuid || (stat.uid === process.getuid() && !(stat.mode & 0o022)));
}

function receiptFor(asset) {
  const { target, version, sourceRevision, archiveSha256, executableSha256, executableBytes } = asset;
  return `${JSON.stringify({ version, target, sourceRevision, archiveSha256, executableSha256, executableBytes })}\n`;
}

async function verifiedExecutable(generation, executable, receipt, asset, signal) {
  const marker = join(generation, 'receipt.json');
  const markerStat = await optionalStat(marker);
  if (!markerStat?.isFile() || markerStat.size !== Buffer.byteLength(receipt)
    || await readFile(marker, { encoding: 'utf8', signal }) !== receipt) {
    return false;
  }

  try {
    await verifyFile(executable, asset.executableBytes, asset.executableSha256, signal);
  } catch (error) {
    if (error.code === 'ENOENT' || error.code === 'asset_integrity_mismatch') return false;
    throw error;
  }
  return process.platform === 'win32' || Boolean((await optionalStat(executable))?.mode & 0o100);
}

async function findGeneration(key, executableName, receipt, asset, signal) {
  let freeDirectory;
  for (let slot = 0; slot < maxGenerations; slot += 1) {
    signal.throwIfAborted();
    const directory = slot === 0 ? key : `${key}.repair-${slot}`;
    const stat = await optionalStat(directory);
    if (!stat) {
      freeDirectory ??= directory;
      continue;
    }

    const executable = join(directory, executableName);
    if (privateDirectory(stat) && await verifiedExecutable(directory, executable, receipt, asset, signal)) {
      return { executable };
    }
  }
  if (freeDirectory) return { directory: freeDirectory };
  throw cacheError('cache_generation_limit', 'ProjectAtlas could not find a usable cache generation. Remove the scoped npm cache while its commands and hosts are stopped.');
}

async function proveRuntime(executable, stage, version, env, signal) {
  const { stdout } = await execFileAsync(executable, ['--format', 'json', '--require-version', version, 'runtime-info'], {
    cwd: stage,
    env: { ...env, PROJECTATLAS_NO_TELEMETRY: '1' },
    timeout: runtimeProofTimeoutMs,
    maxBuffer: 128 * 1024,
    signal,
  });
  const runtime = JSON.parse(stdout);
  if (runtime.project !== 'ProjectAtlas' || runtime.version !== version) {
    throw cacheError('runtime_identity_mismatch', 'The executable did not report the expected ProjectAtlas runtime version.');
  }
}

async function publishGeneration({ root, key, executableName, receipt, asset, env, signal }) {
  const stage = await mkdtemp(join(root, '.stage-'));
  try {
    const archive = join(stage, asset.archiveName);
    const executable = join(stage, executableName);
    const marker = join(stage, 'receipt.json');
    const localArchive = env.PROJECTATLAS_NPM_ARCHIVE;
    if (localArchive && !isAbsolute(localArchive)) {
      throw cacheError('invalid_archive_path', 'PROJECTATLAS_NPM_ARCHIVE must name an absolute path.');
    }
    await acquireArchive(asset, archive, { localArchive, env, signal });
    await extractExecutable(archive, executable, asset, signal);
    await proveRuntime(executable, stage, asset.version, env, signal);
    await writeFile(marker, receipt, { flag: 'wx', mode: 0o600, signal });

    // A resumed stale owner may still reach publication. Reserve a fresh slot and
    // publish only with no-clobber operations, so it cannot alter another result.
    while (true) {
      const current = await findGeneration(key, executableName, receipt, asset, signal);
      if (current.executable) return current.executable;
      try {
        await mkdir(current.directory, { mode: 0o700 });
      } catch (error) {
        if (error.code === 'EEXIST') continue;
        throw error;
      }
      const published = join(current.directory, executableName);
      await link(marker, join(current.directory, 'receipt.json'));
      signal.throwIfAborted();
      await link(executable, published);
      return published;
    }
  } finally {
    await rm(stage, { recursive: true, force: true });
  }
}

export async function materializeNative(asset, env = process.env) {
  const root = cacheDirectory(env);
  await mkdir(root, { mode: 0o700, recursive: true });
  if (!privateDirectory(await lstat(root))) {
    throw cacheError('unsafe_cache_directory', 'The ProjectAtlas cache directory must be owned and writable only by the current user.');
  }

  const executableName = asset.executableMember.endsWith('.exe') ? 'projectatlas.exe' : 'projectatlas';
  const key = join(root, `${asset.target}-${asset.version}-${asset.executableSha256}`);
  const receipt = receiptFor(asset);
  const lease = new AbortController();
  let release;
  try {
    release = await lockfile.lock(key, {
      realpath: false,
      stale: lockStaleMs,
      update: lockStaleMs / 4,
      retries: { retries: 65, minTimeout: 250, maxTimeout: 2_000, randomize: true },
      onCompromised: error => lease.abort(error),
    });
  } catch (error) {
    if (error.code !== 'ELOCKED') throw error;
    throw cacheError('cache_busy', 'Another process is preparing this ProjectAtlas runtime. Retry shortly.');
  }

  try {
    const signal = AbortSignal.any([lease.signal, AbortSignal.timeout(acquisitionTimeoutMs)]);
    const current = await findGeneration(key, executableName, receipt, asset, signal);
    const executable = current.executable
      || await publishGeneration({ root, key, executableName, receipt, asset, env, signal });
    signal.throwIfAborted();
    return executable;
  } finally {
    if (!lease.signal.aborted) await release();
  }
}

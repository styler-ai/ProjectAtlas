import { execFile } from 'node:child_process';
import { link, lstat, mkdir, mkdtemp, readFile, readlink, rm, writeFile } from 'node:fs/promises';
import { homedir } from 'node:os';
import { basename, dirname, isAbsolute, join } from 'node:path';
import { promisify } from 'node:util';
import lockfile from 'proper-lockfile';
import { acquireArchive } from './acquire.mjs';
import { extractExecutable, verifyFile } from './archive.mjs';
import { macCacheAuthority } from './cache-macos.mjs';
import { admitWindowsCache } from './cache-windows.mjs';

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

function privatePermissions(stat) {
  return !process.getuid || (stat.uid === process.getuid() && !(stat.mode & 0o022));
}

function privateDirectory(stat) {
  return stat?.isDirectory() && privatePermissions(stat);
}

function unsafeCacheDirectory() {
  return cacheError('unsafe_cache_directory',
    'The ProjectAtlas cache must be in a private location controlled by the current user.');
}

async function makeDirectory(directory) {
  try {
    await mkdir(directory, { mode: 0o700 });
  } catch (error) {
    if (error.code !== 'EEXIST') throw error;
  }
}

function trustedPosixOwner(stat, uid) {
  return stat.uid === uid || stat.uid === 0;
}

function verifyPosixAncestor(stat, uid) {
  // The macOS admin group and the system administrator are trusted principals.
  const weakerWrites = process.platform === 'darwin' && stat.gid === 80 ? 0o002 : 0o022;
  // A sticky directory owned by the user or root protects each trusted child
  // from replacement while retaining ordinary per-user caches under /tmp.
  if (!stat.isDirectory() || !trustedPosixOwner(stat, uid)
    || ((stat.mode & weakerWrites) && !(stat.mode & 0o1000))) {
    throw unsafeCacheDirectory();
  }
}

async function privatePosixCacheBase(requested, macAuthority) {
  const uid = process.getuid();
  let followedLinks = 0;
  const systemRoot = await lstat('/');
  verifyPosixAncestor(systemRoot, uid);
  if (macAuthority && !await macAuthority('/', systemRoot, false)) throw unsafeCacheDirectory();

  async function resolveDirectory(directory, parts, createMissing) {
    for (const component of parts) {
      if (!component || component === '.') continue;
      if (component === '..') {
        directory = dirname(directory);
        continue;
      }

      const path = join(directory, component);
      let stat = await optionalStat(path);
      if (!stat && createMissing) {
        await makeDirectory(path);
        stat = await lstat(path);
      }
      if (!stat || !trustedPosixOwner(stat, uid)
        || (macAuthority && !await macAuthority(path, stat, false))) {
        throw unsafeCacheDirectory();
      }
      if (stat.isSymbolicLink()) {
        followedLinks += 1;
        if (followedLinks > 32) throw unsafeCacheDirectory();
        const target = await readlink(path);
        directory = await resolveDirectory(
          isAbsolute(target) ? '/' : directory, target.split('/'), false,
        );
        continue;
      }
      verifyPosixAncestor(stat, uid);
      directory = path;
    }
    return directory;
  }

  return resolveDirectory('/', requested.split('/'), true);
}

async function admitCacheDirectory(env, key) {
  const requested = cacheDirectory(env);
  if (process.platform === 'win32') {
    try {
      return { root: requested, blocked: await admitWindowsCache(requested, key, env) };
    } catch {
      throw unsafeCacheDirectory();
    }
  }

  const macAuthority = process.platform === 'darwin' ? macCacheAuthority() : undefined;
  const root = join(await privatePosixCacheBase(dirname(requested), macAuthority), basename(requested));
  await makeDirectory(root);
  const rootStat = await lstat(root);
  if (!privateDirectory(rootStat) || (macAuthority && !await macAuthority(root, rootStat, true))) {
    throw unsafeCacheDirectory();
  }
  return { root, blocked: new Set(), macAuthority };
}

function receiptFor(asset) {
  const { target, version, sourceRevision, archiveSha256, executableSha256, executableBytes } = asset;
  return `${JSON.stringify({ version, target, sourceRevision, archiveSha256, executableSha256, executableBytes })}\n`;
}

async function verifiedExecutable(generation, executable, receipt, asset, signal, macAuthority) {
  const marker = join(generation, 'receipt.json');
  const markerStat = await optionalStat(marker);
  if (!markerStat?.isFile() || !privatePermissions(markerStat) || markerStat.size !== Buffer.byteLength(receipt)
    || (macAuthority && !await macAuthority(marker, markerStat, true))
    || await readFile(marker, { encoding: 'utf8', signal }) !== receipt) {
    return false;
  }

  const executableStat = await optionalStat(executable);
  if (!executableStat?.isFile() || !privatePermissions(executableStat)
    || (process.getuid && !(executableStat.mode & 0o100))
    || (macAuthority && !await macAuthority(executable, executableStat, true))) {
    return false;
  }
  try {
    await verifyFile(executable, asset.executableBytes, asset.executableSha256, signal);
  } catch (error) {
    if (error.code === 'ENOENT' || error.code === 'asset_integrity_mismatch') return false;
    throw error;
  }
  return true;
}

async function findGeneration(key, executableName, receipt, asset, signal, blocked, macAuthority) {
  let freeDirectory;
  for (let slot = 0; slot < maxGenerations; slot += 1) {
    signal.throwIfAborted();
    if (blocked.has(slot)) continue;
    const directory = slot === 0 ? key : `${key}.repair-${slot}`;
    const stat = await optionalStat(directory);
    if (!stat) {
      freeDirectory ??= directory;
      continue;
    }

    const executable = join(directory, executableName);
    if (privateDirectory(stat) && (!macAuthority || await macAuthority(directory, stat, true))
      && await verifiedExecutable(directory, executable, receipt, asset, signal, macAuthority)) {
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

async function publishGeneration({ root, key, executableName, receipt, asset, env, signal, blocked, macAuthority }) {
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
      const current = await findGeneration(key, executableName, receipt, asset, signal, blocked, macAuthority);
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
  const keyName = `${asset.target}-${asset.version}-${asset.executableSha256}`;
  const { root, blocked, macAuthority } = await admitCacheDirectory(env, keyName);
  const executableName = asset.executableMember.endsWith('.exe') ? 'projectatlas.exe' : 'projectatlas';
  const key = join(root, keyName);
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
    const current = await findGeneration(key, executableName, receipt, asset, signal, blocked, macAuthority);
    const executable = current.executable
      || await publishGeneration({ root, key, executableName, receipt, asset, env, signal, blocked, macAuthority });
    signal.throwIfAborted();
    return executable;
  } finally {
    if (!lease.signal.aborted) await release();
  }
}

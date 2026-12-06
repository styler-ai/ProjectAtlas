import { execFile } from 'node:child_process';
import { lstat } from 'node:fs/promises';
import { userInfo } from 'node:os';
import { promisify } from 'node:util';

const execFileAsync = promisify(execFile);
const toolOptions = { cwd: '/', env: { LC_ALL: 'C' }, timeout: 8_000, maxBuffer: 64 * 1024 };
const readOnlyRights = new Set([
  'read', 'list', 'search', 'execute', 'readattr', 'readextattr', 'readsecurity',
  'file_inherit', 'directory_inherit', 'limit_inherit', 'only_inherit',
]);

export function safeAclListing(listing, trusted, managed) {
  const [header, ...rules] = listing.trimEnd().split('\n');
  if (!/^[-dl][rwxstST-]{9}[+ @]?\s/u.test(header)
    || (header[10] === '+' && rules.length === 0)) {
    return false;
  }
  return rules.every((rule, index) => {
    const parsed = /^\s+(\d+): (.+?)(?: inherited)? (allow|deny) ([a-z_,]+)$/u.exec(rule);
    if (!parsed || Number(parsed[1]) !== index) return false;
    const [, , principal, effect, rightsText] = parsed;
    if (effect === 'deny' || trusted.has(principal)) return true;
    const rights = rightsText.split(',');
    return (!managed && rights.includes('only_inherit'))
      || rights.every(right => readOnlyRights.has(right));
  });
}

async function volumeEnforcesOwnership(path) {
  const { stdout } = await execFileAsync('/bin/df', ['-P', path], toolOptions);
  const device = stdout.trimEnd().split('\n').at(-1).match(/^\/dev\/(disk\d+(?:s\d+)*)\s/u)?.[1];
  if (!device) return false;
  const { stdout: info } = await execFileAsync('/usr/sbin/diskutil', ['info', '-plist', device], toolOptions);
  return /<key>GlobalPermissionsEnabled<\/key>\s*<true\s*\/>/u.test(info)
    || /<key>WritableVolume<\/key>\s*<false\s*\/>/u.test(info);
}

export function macCacheAuthority() {
  const { username, uid } = userInfo();
  const trusted = new Set(['user:root', 'user:0', `user:${username}`, `user:${uid}`, 'group:admin', 'group:80']);
  const volumes = new Map();
  return async (path, stat, managed) => {
    try {
      const { stdout } = await execFileAsync('/bin/ls', ['-bdelnP', path], toolOptions);
      if (!safeAclListing(stdout, trusted, managed)) return false;
      // The parent of an admitted symlink already proved its volume. Its
      // target is checked separately after resolution.
      if (!stat.isSymbolicLink()) {
        if (!volumes.has(stat.dev)) volumes.set(stat.dev, await volumeEnforcesOwnership(path));
        if (!volumes.get(stat.dev)) return false;
      }
      const current = await lstat(path);
      return current.dev === stat.dev && current.ino === stat.ino && current.uid === stat.uid
        && current.gid === stat.gid && current.mode === stat.mode;
    } catch {
      return false;
    }
  };
}

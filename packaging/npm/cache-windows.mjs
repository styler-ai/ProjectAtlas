import { execFile } from 'node:child_process';
import { readFile } from 'node:fs/promises';
import { isAbsolute, join } from 'node:path';
import { promisify } from 'node:util';

const execFileAsync = promisify(execFile);
const script = new URL('./admit-windows-cache.ps1', import.meta.url);

export async function admitWindowsCache(root, key, env) {
  const systemRoot = env.SystemRoot;
  if (!systemRoot || !isAbsolute(systemRoot)) throw new Error('Windows system path is unavailable.');
  const system = join(systemRoot, 'System32');
  const powerShellHome = join(system, 'WindowsPowerShell', 'v1.0');
  const powershell = join(powerShellHome, 'powershell.exe');
  const encoded = Buffer.from(await readFile(script, 'utf8'), 'utf16le').toString('base64');
  const { stdout } = await execFileAsync(powershell,
    ['-NoLogo', '-NoProfile', '-NonInteractive', '-EncodedCommand', encoded], {
      cwd: system,
      env: {
        SystemRoot: systemRoot,
        WINDIR: systemRoot,
        PATH: system,
        PSModulePath: join(powerShellHome, 'Modules'),
        PROJECTATLAS_CACHE_ROOT: root,
        PROJECTATLAS_CACHE_KEY: key,
        PROJECTATLAS_CACHE_NODE: process.execPath,
      },
      windowsHide: true,
      timeout: 15_000,
      maxBuffer: 8 * 1024,
    });
  const blocked = JSON.parse(stdout);
  if (!Array.isArray(blocked) || !blocked.every(slot => Number.isInteger(slot) && slot >= 0 && slot < 32)) {
    throw new Error('Unexpected Windows cache admission result.');
  }
  return new Set(blocked);
}

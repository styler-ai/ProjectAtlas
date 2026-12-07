import { execFile } from 'node:child_process';
import { realpath } from 'node:fs';
import { readFile } from 'node:fs/promises';
import { isAbsolute, join, win32 } from 'node:path';
import { createInterface } from 'node:readline';
import { promisify } from 'node:util';

const realpathNative = promisify(realpath.native);
const script = new URL('./admit-windows-cache.ps1', import.meta.url);

export async function admitWindowsCache(root, key, env) {
  const systemRoot = env.SystemRoot;
  if (!systemRoot || !isAbsolute(systemRoot)) throw new Error('Windows system path is unavailable.');
  const system = join(systemRoot, 'System32');
  const powerShellHome = join(system, 'WindowsPowerShell', 'v1.0');
  const powershell = join(powerShellHome, 'powershell.exe');
  const encoded = Buffer.from(await readFile(script, 'utf8'), 'utf16le').toString('base64');
  const requestedDrive = win32.parse(root).root.replaceAll('/', '\\').toUpperCase();
  const timeout = 15_000;
  const deadline = performance.now() + timeout;
  let admittedDrive;
  let canonicalizationError;
  const stdout = await new Promise((resolve, reject) => {
    let finished = false;
    const child = execFile(powershell,
      ['-NoLogo', '-NoProfile', '-NonInteractive', '-EncodedCommand', encoded], {
        cwd: system,
        env: {
          SystemRoot: systemRoot,
          WINDIR: systemRoot,
          PATH: system,
          PSModulePath: join(powerShellHome, 'Modules'),
          PROJECTATLAS_CACHE_ROOT: root,
          PROJECTATLAS_CACHE_KEY: key,
        },
        windowsHide: true,
        timeout,
        maxBuffer: 8 * 1024,
      }, (error, output, diagnostic) => {
        finished = true;
        lines.close();
        if (error) {
          // Keep the bounded callback streams available to the native admission
          // test. The public cache boundary still reports the generic refusal.
          reject(Object.assign(canonicalizationError ?? error, { stdout: output, stderr: diagnostic }));
        } else {
          resolve(output);
        }
      });
    const lines = createInterface({ input: child.stdout, crlfDelay: Infinity });
    child.once('exit', () => { finished = true; });
    // PowerShell can close its input before the reply when preflight fails.
    // The execFile callback reports that subprocess failure.
    child.stdin.on('error', error => {
      if (error.code !== 'EPIPE') canonicalizationError ??= error;
    });
    lines.on('error', error => {
      canonicalizationError ??= error;
      child.kill();
    });
    lines.once('line', async drive => {
      try {
        if (/^[A-Za-z]:\\$/.test(drive) && drive.toUpperCase() === requestedDrive) {
          const physicalDrive = await realpathNative(requestedDrive);
          if (physicalDrive.toUpperCase() === requestedDrive) admittedDrive = drive;
        }
      } catch (error) {
        canonicalizationError = error;
      } finally {
        if (!finished && performance.now() < deadline && !child.stdin.destroyed) {
          child.stdin.end(admittedDrive ? 'admit\n' : 'refuse\n');
        }
      }
    });
  });
  const output = stdout.trimEnd().split(/\r?\n/);
  if (canonicalizationError) throw canonicalizationError;
  if (!admittedDrive || output.length !== 2 || output[0] !== admittedDrive) {
    throw new Error('Unexpected Windows cache admission result.');
  }
  const blocked = JSON.parse(output[1]);
  if (!Array.isArray(blocked) || !blocked.every(slot => Number.isInteger(slot) && slot >= 0 && slot < 32)) {
    throw new Error('Unexpected Windows cache admission result.');
  }
  return new Set(blocked);
}

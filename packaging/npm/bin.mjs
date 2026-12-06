#!/usr/bin/env node
import { spawn } from 'node:child_process';
import { constants } from 'node:os';
import { installedRuntime, reportFailure } from './installed-runtime.mjs';

try {
  const executable = await installedRuntime();
  const args = process.argv.slice(2);
  if (process.platform !== 'win32') {
    process.execve(executable, [executable, ...args], process.env);
  } else {
    // Both processes share the console. Let the native child handle Ctrl+C.
    const waitForChild = () => {};
    process.on('SIGINT', waitForChild);
    const child = spawn(executable, args, { stdio: 'inherit', shell: false });
    child.once('error', reportFailure);
    child.once('exit', (code, signal) => {
      process.removeListener('SIGINT', waitForChild);
      process.exitCode = code ?? (128 + (constants.signals[signal] || 1));
    });
  }
} catch (error) {
  reportFailure(error);
}

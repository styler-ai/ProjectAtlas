import { installedRuntime, reportFailure } from './installed-runtime.mjs';

try {
  process.stdout.write(`${await installedRuntime()}\n`);
} catch (error) {
  reportFailure(error);
}

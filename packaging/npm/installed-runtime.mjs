import { readFile } from 'node:fs/promises';
import { materializeNative } from './cache.mjs';
import { nativeAssetForHost } from './native-assets.mjs';

export async function installedRuntime() {
  const [major, minor] = process.versions.node.split('.').map(Number);
  if (major < 22 || (major === 22 && minor < 21)
    || (process.platform !== 'win32' && typeof process.execve !== 'function')) {
    throw Object.assign(new Error('ProjectAtlas requires Node 22.21 or later with native process launch support.'), {
      code: 'unsupported_node_version',
    });
  }

  const [packageJson, manifestJson] = await Promise.all([
    readFile(new URL('./package.json', import.meta.url), 'utf8'),
    readFile(new URL('./native-assets.json', import.meta.url), 'utf8'),
  ]);
  const { version } = JSON.parse(packageJson);
  const asset = nativeAssetForHost(JSON.parse(manifestJson), version);
  return materializeNative(asset);
}

export function reportFailure(error) {
  process.stderr.write(`ProjectAtlas npm (${error.code || 'runtime_setup_failed'}): ${error.message}\n`);
  process.exitCode = 1;
}

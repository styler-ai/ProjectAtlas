import { createReadStream, createWriteStream } from 'node:fs';
import { lstat, readFile } from 'node:fs/promises';
import { Agent, get } from 'node:https';
import { pipeline } from 'node:stream/promises';
import { limitBytes } from './archive.mjs';

const releaseHosts = new Set([
  'github.com',
  'release-assets.githubusercontent.com',
  'objects.githubusercontent.com',
  'github-releases.githubusercontent.com',
]);
const redirectCodes = new Set([301, 302, 303, 307, 308]);
const maxRedirects = 5;

function acquireError(code, message) {
  return Object.assign(new Error(message), { code });
}

function approvedReleaseUrl(url) {
  return url.protocol === 'https:' && releaseHosts.has(url.hostname)
    && !url.port && !url.username && !url.password;
}

async function releaseAgent(env) {
  const httpsProxy = env.npm_config_https_proxy || env.https_proxy || env.HTTPS_PROXY
    || env.npm_config_proxy || env.http_proxy || env.HTTP_PROXY;
  const noProxy = env.npm_config_noproxy ?? env.no_proxy ?? env.NO_PROXY;
  const proxyEnv = {};
  if (httpsProxy) proxyEnv.HTTPS_PROXY = httpsProxy;
  if (noProxy !== undefined) proxyEnv.NO_PROXY = noProxy;
  const ca = env.npm_config_cafile ? await readFile(env.npm_config_cafile) : undefined;
  return new Agent({ proxyEnv, ca, rejectUnauthorized: true });
}

function getResponse(url, agent, signal) {
  return new Promise((resolve, reject) => {
    const request = get(url, {
      agent,
      signal,
      headers: { accept: 'application/octet-stream', 'user-agent': 'projectatlas-npm' },
    }, resolve);
    request.once('error', () => reject(acquireError('asset_download_failed',
      'Could not download the ProjectAtlas release asset. Check network and proxy settings.')));
  });
}

async function downloadArchive(asset, destination, env, signal) {
  const agent = await releaseAgent(env);
  let url = new URL(asset.url);
  try {
    for (let count = 0; count <= maxRedirects; count += 1) {
      if (!approvedReleaseUrl(url)) {
        throw acquireError('asset_download_failed', 'The ProjectAtlas asset redirect left its approved HTTPS origin.');
      }
      const response = await getResponse(url, agent, signal);
      if (response.statusCode === 200) {
        await pipeline(response, limitBytes(asset.archiveBytes),
          createWriteStream(destination, { flags: 'wx', mode: 0o600 }), { signal });
        return;
      }
      response.destroy();
      const location = response.headers.location;
      if (!redirectCodes.has(response.statusCode) || !location) {
        throw acquireError('asset_download_failed', `GitHub returned status ${response.statusCode} for the ProjectAtlas asset.`);
      }
      url = new URL(location, url);
    }
    throw acquireError('asset_download_failed', 'The ProjectAtlas asset exceeded the redirect limit.');
  } finally {
    agent.destroy();
  }
}

export async function acquireArchive(asset, destination, { localArchive, env = process.env, signal }) {
  if (localArchive) {
    const stat = await lstat(localArchive);
    if (!stat.isFile() || stat.size !== asset.archiveBytes) {
      throw acquireError('asset_integrity_mismatch', 'The supplied ProjectAtlas archive has an unexpected file type or size.');
    }
    await pipeline(createReadStream(localArchive, { signal }), limitBytes(asset.archiveBytes),
      createWriteStream(destination, { flags: 'wx', mode: 0o600 }), { signal });
    return;
  }
  if (env.PROJECTATLAS_NPM_OFFLINE === '1' || env.npm_config_offline === 'true') {
    throw acquireError('offline_cache_miss', 'No verified cached runtime is available. Supply the matching local release archive.');
  }
  await downloadArchive(asset, destination, env, signal);
}

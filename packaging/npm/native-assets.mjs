const targets = new Map([
  ['linux/x64', 'x86_64-unknown-linux-gnu'],
  ['win32/x64', 'x86_64-pc-windows-msvc'],
  ['darwin/x64', 'x86_64-apple-darwin'],
  ['darwin/arm64', 'aarch64-apple-darwin'],
]);

const component = '(?:0|[1-9][0-9]*)';
const packageVersionPattern = new RegExp(
  `^${component}\\.${component}\\.${component}(?:-rc[1-9][0-9]*)?$`,
);
const sha256Pattern = /^[a-f0-9]{64}$/;
const revisionPattern = /^[a-f0-9]{40}$/;

function exactMatch(pattern, value) {
  return typeof value === 'string' && pattern.exec(value)?.[0] === value;
}

function assetError(code, message) {
  return Object.assign(new Error(message), { code });
}

function invalidManifest(message) {
  return assetError('invalid_asset_manifest', message);
}

function validAsset(asset) {
  return asset != null
    && exactMatch(sha256Pattern, asset.archiveSha256)
    && exactMatch(sha256Pattern, asset.executableSha256)
    && Number.isSafeInteger(asset.archiveBytes)
    && asset.archiveBytes > 0
    && Number.isSafeInteger(asset.executableBytes)
    && asset.executableBytes > 0;
}

export function releaseAssetLocations(version) {
  if (!exactMatch(packageVersionPattern, version)) {
    throw invalidManifest('ProjectAtlas requires an exact stable or RC release version.');
  }
  return [...targets.values()].map(target => {
    const windows = target.endsWith('-windows-msvc');
    const tag = `v${version}`;
    const archiveFormat = windows ? 'zip' : 'tar.gz';
    const archiveName = `projectatlas-${tag}-${target}.${archiveFormat}`;
    return {
      target,
      archiveName,
      archiveFormat,
      url: `https://github.com/styler-ai/ProjectAtlas/releases/download/${tag}/${archiveName}`,
      executableMember: windows ? 'projectatlas.exe' : 'projectatlas/projectatlas',
    };
  });
}

export function validateNativeManifest(manifest, packageVersion) {
  if (!exactMatch(packageVersionPattern, packageVersion) || manifest?.version !== packageVersion) {
    throw invalidManifest('The native asset manifest must match the installed ProjectAtlas package version.');
  }
  if (!exactMatch(revisionPattern, manifest.sourceRevision)) {
    throw invalidManifest('The native asset manifest must identify its release source revision.');
  }
  const { assets } = manifest;
  if (assets == null || Object.keys(assets).length !== targets.size) {
    throw invalidManifest('The native asset manifest must cover all four release targets.');
  }
  for (const requiredTarget of targets.values()) {
    if (!Object.hasOwn(assets, requiredTarget) || !validAsset(assets[requiredTarget])) {
      throw invalidManifest(`The native asset manifest has an invalid entry for ${requiredTarget}.`);
    }
  }
}

// Package metadata supplies hashes and sizes. Release routing stays fixed in code.
export function nativeAssetForHost(manifest, packageVersion, host = {
  platform: process.platform,
  arch: process.arch,
  glibc: process.platform === 'linux' && Boolean(process.report.getReport().header.glibcVersionRuntime),
}) {
  const { platform, arch, glibc } = host;
  const target = targets.get(`${platform}/${arch}`);
  if (!target) {
    throw assetError('unsupported_target', `ProjectAtlas has no npm runtime for ${platform}/${arch}.`);
  }
  if (platform === 'linux' && glibc !== true) {
    throw assetError('unsupported_target', 'The ProjectAtlas Linux npm runtime requires glibc.');
  }

  validateNativeManifest(manifest, packageVersion);
  const location = releaseAssetLocations(packageVersion).find(asset => asset.target === target);
  const { archiveSha256, executableSha256, archiveBytes, executableBytes } = manifest.assets[target];
  return {
    ...location,
    version: packageVersion,
    sourceRevision: manifest.sourceRevision,
    archiveSha256,
    executableSha256,
    archiveBytes,
    executableBytes,
  };
}

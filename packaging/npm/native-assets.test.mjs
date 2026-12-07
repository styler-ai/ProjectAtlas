import assert from 'node:assert/strict';
import test from 'node:test';
import { nativeAssetForHost } from './native-assets.mjs';

const version = '0.6.0-rc1';
const hosts = [
  [{ platform: 'linux', arch: 'x64', glibc: true }, 'x86_64-unknown-linux-gnu'],
  [{ platform: 'win32', arch: 'x64' }, 'x86_64-pc-windows-msvc'],
  [{ platform: 'darwin', arch: 'x64' }, 'x86_64-apple-darwin'],
  [{ platform: 'darwin', arch: 'arm64' }, 'aarch64-apple-darwin'],
];

function manifest() {
  return {
    version,
    sourceRevision: 'a'.repeat(40),
    assets: Object.fromEntries(hosts.map(([, target]) => [target, {
      archiveSha256: 'b'.repeat(64),
      executableSha256: 'c'.repeat(64),
      archiveBytes: 1200,
      executableBytes: 1800,
    }])),
  };
}

test('selects the exact release archive and executable member for every supported tuple', () => {
  for (const [host, target] of hosts) {
    const asset = nativeAssetForHost(manifest(), version, host);
    const windows = host.platform === 'win32';
    const expectedArchive = `projectatlas-v${version}-${target}.${windows ? 'zip' : 'tar.gz'}`;
    assert.equal(asset.target, target);
    assert.equal(asset.archiveName, expectedArchive);
    assert.equal(asset.executableMember, windows ? 'projectatlas.exe' : 'projectatlas/projectatlas');
    assert.equal(asset.archiveSha256, 'b'.repeat(64));
    assert.equal(asset.executableSha256, 'c'.repeat(64));
    assert.equal(asset.url, `https://github.com/styler-ai/ProjectAtlas/releases/download/v${version}/${expectedArchive}`);
  }
});

test('refuses unsupported systems instead of selecting another tuple', () => {
  for (const host of [
    { platform: 'linux', arch: 'x64', glibc: false },
    { platform: 'linux', arch: 'arm64', glibc: true },
    { platform: 'win32', arch: 'arm64' },
    { platform: 'freebsd', arch: 'x64' },
  ]) {
    assert.throws(() => nativeAssetForHost(manifest(), version, host), { code: 'unsupported_target' });
  }
});

test('validates the complete manifest before selecting an asset', () => {
  const [host, target] = hosts[0];
  const mismatched = manifest();
  const malformed = manifest();
  const incomplete = manifest();
  mismatched.version = '0.6.0-rc2';
  malformed.assets[target].archiveSha256 = 'b'.repeat(64) + '\n';
  delete incomplete.assets[hosts[1][1]];
  for (const candidate of [mismatched, malformed, incomplete]) {
    assert.throws(() => nativeAssetForHost(candidate, version, host), { code: 'invalid_asset_manifest' });
  }
  assert.throws(() => nativeAssetForHost(manifest(), `${version}\n`, host), { code: 'invalid_asset_manifest' });
});

test('keeps archive routing and extraction names bound to the release contract', () => {
  const [host, target] = hosts[0];
  const input = manifest();
  input.assets[target].url = 'https://example.invalid/another-file';
  input.assets[target].executableMember = 'another-file';
  const asset = nativeAssetForHost(input, version, host);
  assert.equal(new URL(asset.url).hostname, 'github.com');
  assert.equal(asset.executableMember, 'projectatlas/projectatlas');
});

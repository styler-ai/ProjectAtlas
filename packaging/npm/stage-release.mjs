import { constants } from 'node:fs';
import { copyFile, lstat, mkdir, readFile, writeFile } from 'node:fs/promises';
import { join } from 'node:path';
import { packagedExecutableSize } from './archive.mjs';
import { releaseAssetLocations, validateNativeManifest } from './native-assets.mjs';

const [version, sourceRevision, archives, proofs, destination, ...extra] = process.argv.slice(2);
if (!destination || extra.length || !/^[a-f0-9]{40}$/.test(sourceRevision)) {
  throw new Error('Usage: npm run stage-release -- <version> <source-revision> <archive-dir> <proof-dir> <new-output-dir>');
}

async function packagedAsset(location) {
  const { archiveName, executableMember } = location;
  const archive = join(archives, archiveName);
  const proof = await readFile(join(proofs, `${archiveName}.sha256`), 'utf8');
  const entries = proof.replace(/^\uFEFF/, '').trimEnd().split(/\r?\n/);
  const rows = entries.map(row => /^([a-f0-9]{64}) {2}([^\r\n]+)$/.exec(row));
  if (rows.length !== 2 || rows[0]?.[2] !== archiveName || rows[1]?.[2] !== executableMember) {
    throw new Error(`Unexpected packaged contract digest proof for ${archiveName}.`);
  }

  const stat = await lstat(archive);
  if (!stat.isFile()) throw new Error(`Expected a regular release archive for ${archiveName}.`);
  const metadata = { archiveSha256: rows[0][1], executableSha256: rows[1][1], archiveBytes: stat.size };
  const executableBytes = await packagedExecutableSize(archive, { ...location, ...metadata });
  return [location.target, { ...metadata, executableBytes }];
}

const assets = Object.fromEntries(await Promise.all(releaseAssetLocations(version).map(packagedAsset)));
const manifest = { version, sourceRevision, assets };
validateNativeManifest(manifest, version);

const sourceFile = name => new URL(`./${name}`, import.meta.url);
const { private: _private, scripts, ...pkg } = JSON.parse(await readFile(sourceFile('package.json'), 'utf8'));
const lock = JSON.parse(await readFile(sourceFile('package-lock.json'), 'utf8'));
lock.version = version;
lock.packages[''].version = version;

await mkdir(destination, { mode: 0o700 });
const json = (file, value) => writeFile(join(destination, file), `${JSON.stringify(value, null, 2)}\n`, { flag: 'wx' });
const copy = (from, to) => copyFile(sourceFile(from), join(destination, to), constants.COPYFILE_EXCL);
await Promise.all([
  ...pkg.files.filter(file => file !== 'native-assets.json').map(file => copy(file, file)),
  copy('../../LICENSE', 'LICENSE'),
  copy('README.md', 'README.md'),
  json('package.json', { ...pkg, version, files: [...pkg.files, 'npm-shrinkwrap.json'], scripts: { materialize: scripts.materialize } }),
  json('npm-shrinkwrap.json', lock),
  json('native-assets.json', manifest),
]);

import { createHash } from 'node:crypto';
import { createReadStream, createWriteStream } from 'node:fs';
import { lstat } from 'node:fs/promises';
import { Transform } from 'node:stream';
import { pipeline } from 'node:stream/promises';
import { entries } from 'tar';
import yauzl from 'yauzl';

const zipUnixFileTypeMask = 0o170000;
const zipUnixRegularFile = 0o100000;
const zipDosDirectory = 0x10;

function integrityError(message) {
  return Object.assign(new Error(message), { code: 'asset_integrity_mismatch' });
}

export async function verifyFile(path, expectedBytes, expectedSha256, signal) {
  const stat = await lstat(path);
  if (!stat.isFile() || stat.size !== expectedBytes) {
    throw integrityError('The ProjectAtlas asset has an unexpected file type or size.');
  }

  await verifyStream(createReadStream(path, { signal }), expectedBytes, expectedSha256);
}

async function verifyStream(stream, expectedBytes, expectedSha256) {
  const hash = createHash('sha256');
  let bytes = 0;
  for await (const chunk of stream) {
    bytes += chunk.length;
    if (bytes > expectedBytes) {
      throw integrityError('The ProjectAtlas asset exceeded its verified size.');
    }
    hash.update(chunk);
  }
  if (bytes !== expectedBytes || hash.digest('hex') !== expectedSha256) {
    throw integrityError('The ProjectAtlas asset did not match its release SHA-256.');
  }
}

async function* tarMembers(archive, signal) {
  const stream = createReadStream(archive, { signal });
  for await (const entry of entries(stream, { strict: true })) {
    yield {
      name: entry.path,
      regular: entry.type === 'File',
      bytes: entry.size,
      body: () => entry.body,
    };
  }
}

async function* zipMembers(archive, signal) {
  const zip = await yauzl.openPromise(archive, { autoClose: false, strictFileNames: true });
  try {
    for await (const entry of zip.eachEntry()) {
      signal?.throwIfAborted();
      const attributes = entry.externalFileAttributes;
      const fileType = (attributes >>> 16) & zipUnixFileTypeMask;
      yield {
        name: entry.fileName,
        regular: (fileType === 0 || fileType === zipUnixRegularFile)
          && (attributes & zipDosDirectory) === 0,
        bytes: entry.uncompressedSize,
        body: () => zip.openReadStreamPromise(entry),
      };
    }
  } finally {
    zip.close();
  }
}

export function limitBytes(limit) {
  let bytes = 0;
  return new Transform({
    transform(chunk, _encoding, done) {
      bytes += chunk.length;
      if (bytes > limit) {
        done(integrityError('The native executable exceeded its declared size.'));
      } else {
        done(null, chunk);
      }
    },
  });
}

async function inspectArchive(archive, asset, consume, signal) {
  await verifyFile(archive, asset.archiveBytes, asset.archiveSha256, signal);
  const members = asset.archiveFormat === 'zip' ? zipMembers(archive, signal) : tarMembers(archive, signal);

  let executableBytes;
  for await (const member of members) {
    if (member.name !== asset.executableMember) {
      continue;
    }
    if (executableBytes !== undefined || !member.regular || !Number.isSafeInteger(member.bytes) || member.bytes <= 0
      || (asset.executableBytes !== undefined && member.bytes !== asset.executableBytes)) {
      throw integrityError('The native archive must contain one regular executable of the declared size.');
    }
    executableBytes = member.bytes;
    await consume(await member.body(), executableBytes);
  }
  if (executableBytes === undefined) {
    throw integrityError('The native archive omitted its expected executable.');
  }
  return executableBytes;
}

// Archive and output paths belong to a private, newly created staging directory.
export async function extractExecutable(archive, destination, asset, signal) {
  await inspectArchive(archive, asset, (stream, size) => pipeline(stream, limitBytes(size),
    createWriteStream(destination, { flags: 'wx', mode: 0o700 }), { signal }), signal);
  await verifyFile(destination, asset.executableBytes, asset.executableSha256, signal);
}

// The build supplies the two digests. Derive and verify the member size from those fixed bytes.
export async function packagedExecutableSize(archive, asset) {
  return inspectArchive(archive, asset, (stream, size) => verifyStream(stream, size, asset.executableSha256));
}

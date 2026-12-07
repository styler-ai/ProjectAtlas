import assert from 'node:assert/strict';
import { posix } from 'node:path';
import test from 'node:test';
import { safeAclListing } from './cache-macos.mjs';

const trusted = new Set(['user:runner', 'user:root', 'group:admin']);
const cache = posix.join('/', 'fixture', 'cache');
const listing = rules => `drwx------+  2 501 20 64 Nov 1 11:35 ${cache}\n${rules}\n`;

test('recognizes observed macOS inherited read and deny-only ACLs', () => {
  assert.equal(safeAclListing(listing(
    ' 0: group:everyone deny delete\n 1: group:staff inherited allow list,search,readattr\n 2: user:runner allow delete,add_file',
  ), trusted, true), true);
  assert.equal(safeAclListing(`drwx------@ 2 501 20 64 Nov 1 11:35 ${cache}\n`, trusted, true), true);
});

test('rejects weaker ACL mutations and unverifiable macOS listings', () => {
  for (const acl of [
    ' 0: group:everyone allow delete',
    ' 0: user:other allow write,delete_child',
    ' 0: group:staff allow directory_inherit,only_inherit,writesecurity',
    ' 0: group:everyone unknown read',
    ' 1: group:everyone allow read',
    '',
  ]) {
    assert.equal(safeAclListing(listing(acl), trusted, true), false, acl);
  }
  assert.equal(safeAclListing(listing(
    ' 0: group:staff allow directory_inherit,only_inherit,writeattr',
  ), trusted, false), true);
});

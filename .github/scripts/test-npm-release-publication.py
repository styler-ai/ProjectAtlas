"""Use local package inputs to test prerelease publication decisions."""

import base64
import copy
import hashlib
import importlib.util
import io
import json
import tarfile
import tempfile
import unittest
from pathlib import Path


path = Path(__file__).with_name("npm-release-publication.py")
spec = importlib.util.spec_from_file_location("npm_release_publication", path)
publication = importlib.util.module_from_spec(spec)
spec.loader.exec_module(publication)

VERSION = publication.parse_release_version("v0.6.0-rc2", source="release")
REVISION = "ab" * 20
REPO = "https://github.com/styler-ai/ProjectAtlas"
REGISTRY = publication.REGISTRY


class PublicationTests(unittest.TestCase):
    def setUp(self):
        temporary = tempfile.TemporaryDirectory()
        self.addCleanup(temporary.cleanup)
        self.root = Path(temporary.name)
        self.tarball = self.root / "projectatlas.tgz"
        self.release = {"tag_name": VERSION.tag, "draft": False, "prerelease": True, "assets": []}
        native = {"version": VERSION.package_version, "sourceRevision": REVISION, "assets": {}}
        checksums = []
        for target, extension in publication.TARGETS.items():
            filename = f"projectatlas-{VERSION.tag}-{target}.{extension}"
            data = target.encode()
            (self.root / filename).write_bytes(data)
            sha = hashlib.sha256(data).hexdigest()
            native["assets"][target] = {"archiveSha256": sha, "archiveBytes": len(data)}
            self.release["assets"].append({
                "name": filename, "digest": f"sha256:{sha}", "size": len(data), "state": "uploaded",
            })
            checksums.append(f"{sha}  {filename}\n")
        (self.root / "SHA256SUMS").write_text("".join(checksums), encoding="utf-8")
        self.write_staged_package(native)
        self.digest = hashlib.sha512(self.tarball.read_bytes()).digest()
        self.integrity = "sha512-" + base64.b64encode(self.digest).decode()
        self.entry = {
            "name": "projectatlas",
            "version": VERSION.package_version,
            "dist": {
                "integrity": self.integrity,
                "tarball": f"{REGISTRY}/projectatlas/-/projectatlas-{VERSION.package_version}.tgz",
                "attestations": {
                    "url": f"{REGISTRY}/-/npm/v1/attestations/projectatlas@{VERSION.package_version}",
                    "provenance": {"predicateType": publication.PROVENANCE},
                },
            },
        }

    def write_staged_package(self, native):
        config = {
            "name": "projectatlas", "version": VERSION.package_version,
            "repository": {"url": publication.REPOSITORY},
        }
        with tarfile.open(self.tarball, "w:gz") as archive:
            for name, value in (("package.json", config), ("native-assets.json", native)):
                data = json.dumps(value).encode()
                member = tarfile.TarInfo(f"package/{name}")
                member.size = len(data)
                archive.addfile(member, io.BytesIO(data))

    def test_existing_asset_mapping_must_match_prepared_and_hosted_archives(self):
        digest, expected = publication.read_staged_package(self.tarball, VERSION, REVISION)
        self.assertEqual(digest, self.digest)
        publication.verify_prepared_assets(self.root, expected)
        publication.verify_hosted_assets(self.release, VERSION, expected)
        item = self.release["assets"][0]
        item["digest"] = "sha256:" + "0" * 64
        with self.assertRaisesRegex(ValueError, "GitHub archive differs"):
            publication.verify_hosted_assets(self.release, VERSION, expected)
        (self.root / item["name"]).write_bytes(b"x" * item["size"])
        with self.assertRaisesRegex(ValueError, "Prepared GitHub archive differs"):
            publication.verify_prepared_assets(self.root, expected)
        with self.assertRaisesRegex(ValueError, "revision or version"):
            publication.read_staged_package(self.tarball, VERSION, "cd" * 20)

    def test_initial_publish_and_retries_preserve_channel_order(self):
        decision = publication.publication_required
        self.assertTrue(decision(VERSION, self.integrity, None, None))
        self.assertTrue(decision(VERSION, self.integrity, None, {"next": "0.6.0-rc1"}))
        self.assertFalse(decision(VERSION, self.integrity, self.entry, {"next": "0.6.0-rc2"}))
        self.assertFalse(decision(VERSION, self.integrity, self.entry, {"next": "0.6.0-rc10"}))
        with self.assertRaisesRegex(ValueError, "newer npm next"):
            decision(VERSION, self.integrity, None, {"next": "0.6.0-rc10"})
        with self.assertRaisesRegex(ValueError, "expected next"):
            decision(VERSION, self.integrity, self.entry, {})
        with self.assertRaisesRegex(ValueError, "npm latest"):
            decision(VERSION, self.integrity, self.entry, {"latest": "0.6.0-rc2"})
        with self.assertRaisesRegex(ValueError, "differs from the tested"):
            decision(VERSION, "another-integrity", self.entry, {"next": "0.6.0-rc2"})
        self.entry["dist"].pop("attestations")
        with self.assertRaisesRegex(ValueError, "expected provenance"):
            decision(VERSION, self.integrity, self.entry, {"next": "0.6.0-rc2"})

    def audit_proof(self):
        subject = {"name": f"pkg:npm/projectatlas@{VERSION.package_version}",
                   "digest": {"sha512": self.digest.hex()}}
        workflow = {"repository": REPO, "path": ".github/workflows/release.yml", "ref": "refs/heads/main"}
        records = {
            publication.PUBLISH: {"name": "projectatlas", "version": VERSION.package_version,
                                  "registry": REGISTRY},
            publication.PROVENANCE: {"buildDefinition": {
                "externalParameters": {"workflow": workflow},
                "resolvedDependencies": [{"uri": f"git+{REPO}@refs/heads/main",
                                          "digest": {"gitCommit": REVISION}}],
            }},
        }
        bundles = []
        for kind, predicate in records.items():
            payload = json.dumps({"predicateType": kind, "subject": [subject], "predicate": predicate}).encode()
            bundles.append({"predicateType": kind, "bundle": {
                "dsseEnvelope": {"payload": base64.b64encode(payload).decode()},
            }})
        return {"invalid": [], "missing": [], "verified": [{
            "name": "projectatlas", "version": VERSION.package_version,
            "location": "node_modules/projectatlas", "registry": REGISTRY + "/",
            "attestationBundles": bundles,
        }]}

    def test_signature_readback_binds_the_package_revision_and_workflow(self):
        proof = self.audit_proof()
        check = publication.verify_provenance
        check(proof, VERSION, REVISION, self.digest)
        with self.assertRaisesRegex(ValueError, "release revision"):
            check(proof, VERSION, "bb" * 20, self.digest)
        with self.assertRaisesRegex(ValueError, "exact tested bytes"):
            check(proof, VERSION, REVISION, b"wrong")
        other_workflow = copy.deepcopy(proof)
        envelope = other_workflow["verified"][0]["attestationBundles"][1]["bundle"]["dsseEnvelope"]
        statement = json.loads(base64.b64decode(envelope["payload"]))
        statement["predicate"]["buildDefinition"]["externalParameters"]["workflow"]["path"] = "other.yml"
        envelope["payload"] = base64.b64encode(json.dumps(statement).encode()).decode()
        with self.assertRaisesRegex(ValueError, "different workflow"):
            check(other_workflow, VERSION, REVISION, self.digest)
        proof["verified"][0]["attestationBundles"].pop()
        with self.assertRaisesRegex(ValueError, "both publication and provenance"):
            check(proof, VERSION, REVISION, self.digest)


if __name__ == "__main__":
    unittest.main()

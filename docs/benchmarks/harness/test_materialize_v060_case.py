import io
import json
from pathlib import Path
import os
import sys
import tempfile
import unittest
from unittest.mock import patch

from fixture_digest import fixture_digest
from materialize_v060_case import materialize_case, write_bounded_archive


class SourceMaterialization(unittest.TestCase):
    def setUp(self):
        work = tempfile.TemporaryDirectory()
        self.addCleanup(work.cleanup)
        self.root = Path(work.name)
        self.cache = self.root / "cache"
        self.legacy = self.cache / "legacy" / "cobol"
        self.legacy.mkdir(parents=True)
        (self.legacy / "case.cbl").write_text("hello\n")
        self.attempt = self.root / "attempt"
        self.attempt.mkdir()
        self.case = {"fixture_sha256": fixture_digest(self.legacy)}

    def test_isolated_copy_does_not_share_mutable_source_or_reuse_destination(self):
        fixture = materialize_case("cobol-migration", self.cache, self.attempt, self.case)
        self.assertEqual(fixture_digest(fixture), self.case["fixture_sha256"])
        (fixture / "case.cbl").write_text("changed\n")
        self.assertEqual((self.legacy / "case.cbl").read_text(), "hello\n")
        with self.assertRaises(FileExistsError):
            materialize_case("cobol-migration", self.cache, self.attempt, self.case)

    def test_mutated_cache_and_hidden_state_are_refused(self):
        (self.legacy / "case.cbl").write_text("world\n")
        with self.assertRaisesRegex(ValueError, "bytes differ"):
            materialize_case("cobol-migration", self.cache, self.attempt, self.case)
        second = self.root / "second"
        second.mkdir()
        (self.legacy / ".projectatlas").symlink_to(self.root / "absent")
        with self.assertRaisesRegex(ValueError, "ambient state"):
            materialize_case("cobol-migration", self.cache, second, self.case)

    def test_archive_cap_is_enforced_before_unbounded_bytes_reach_disk(self):
        output = io.BytesIO()
        producer = [sys.executable, "-c", "import sys; sys.stdout.buffer.write(b'x' * 2000000)"]
        with patch("materialize_v060_case.MAX_ARCHIVE_BYTES", 90000):
            with self.assertRaisesRegex(ValueError, "byte bound"):
                write_bounded_archive(producer, output)
        self.assertEqual(len(output.getvalue()), 65536)

    def test_legacy_bound_applies_to_the_combined_source_copy(self):
        (self.legacy / 'next.cbl').write_text('three more bytes')
        with patch("materialize_v060_case.MAX_LEGACY_BYTES", 10):
            with self.assertRaisesRegex(ValueError, "byte bound"):
                materialize_case("cobol-migration", self.cache, self.attempt, self.case)
        self.assertLessEqual(sum(path.stat().st_size for path in (self.attempt / 'fixture').iterdir()), 10)

    def test_nested_root_cannot_be_used_as_a_separate_trial(self):
        with self.assertRaisesRegex(ValueError, "separate roots"):
            materialize_case("cobol-migration", self.cache, self.legacy, self.case)

    @unittest.skipUnless("PA_VERIFIED_CACHE" in os.environ, "requires actual pinned local source cache")
    def test_pinned_three_sources_match_control_digests_without_ambient_state(self):
        real_cache = Path(os.environ["PA_VERIFIED_CACHE"])
        cases = json.loads((real_cache / "verified-source-cases.json").read_text())["cases"]
        for name, case in cases.items():
            with self.subTest(case=name):
                root = self.root / name
                root.mkdir()
                fixture = materialize_case(name, real_cache, root, case)
                self.assertEqual(fixture_digest(fixture), case["fixture_sha256"])
                self.assertTrue((fixture / case["warmup_anchor"]).is_file())
                self.assertFalse((fixture / ".git").exists())
                self.assertFalse((fixture / ".projectatlas").exists())


if __name__ == "__main__":
    unittest.main()

"""Regression controls for the isolated release transition."""

from contextlib import closing
from pathlib import Path
import runpy
import sqlite3
import tempfile
import unittest

helpers = runpy.run_path(str(Path(__file__).with_name("verify-current-stable-roundtrip.py")))
transfer = helpers["transfer_snapshot"]
hashes = helpers["persistent_database_hashes"]


class RoundtripTests(unittest.TestCase):
    def test_refusal_detects_database_bytes_and_nonempty_wal(self):
        with tempfile.TemporaryDirectory() as root:
            database = Path(root).resolve() / "project.db"
            wal = database.with_name("project.db-wal")
            database.write_bytes(b"first")
            before = hashes(database)
            wal.touch()
            self.assertEqual(hashes(database), before)
            wal.write_bytes(b"frame")
            frame = hashes(database)
            self.assertNotEqual(frame, before)
            wal.write_bytes(b"other")
            self.assertNotEqual(hashes(database), frame)
            wal.unlink()
            database.write_bytes(b"other")
            self.assertNotEqual(hashes(database), before)

    def test_independent_snapshots_include_committed_wal_and_preserve_missing_path(self):
        with tempfile.TemporaryDirectory() as root, closing(sqlite3.connect(":memory:")) as stable, \
                closing(sqlite3.connect(":memory:")) as candidate:
            path = Path(root).resolve() / "fixture #1.db"
            with self.assertRaises(sqlite3.OperationalError):
                transfer(path, stable)
            self.assertFalse(path.exists())
            with closing(sqlite3.connect(path)) as writer:
                self.assertEqual(writer.execute("PRAGMA journal_mode=WAL").fetchone(), ("wal",))
                writer.execute("CREATE TABLE context(value TEXT)")
                for version, snapshot in (("stable", stable), ("candidate", candidate)):
                    writer.execute("DELETE FROM context")
                    writer.execute("INSERT INTO context VALUES (?)", (version,))
                    writer.commit()
                    self.assertGreater(path.with_name(path.name + "-wal").stat().st_size, 0)
                    transfer(path, snapshot)
            for version, snapshot in (("stable", stable), ("candidate", candidate)):
                transfer(path, snapshot, restore=True)
                with closing(sqlite3.connect(path)) as reader:
                    self.assertEqual(reader.execute("SELECT value FROM context").fetchall(), [(version,)])


if __name__ == "__main__":
    unittest.main()

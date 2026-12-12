#!/usr/bin/env python3
"""Exercise the tagged-PDF repair with two real native predecessors."""

import argparse
from contextlib import closing
import json
import os
from pathlib import Path
import platform
import shutil
import sqlite3
import subprocess
import tempfile

from importlib.machinery import SourceFileLoader
from types import ModuleType


PUBLISHED = ModuleType("published_predecessor")
SourceFileLoader(PUBLISHED.__name__, str(Path(__file__).with_name("prepare-published-predecessor.py"))).exec_module(PUBLISHED)
FILE = "documents/inventory.pdf"
FIXTURE_SHA256 = "75ad78d6fe36b6822d6f5d087619c092e864c67a690af3cc300e5aa3d5f21c4e"
GAP = "document_text_incomplete:resource_limit:execution_fuel"
PURPOSE = "Inventory report used by the storage team."
QUERY = "Sample item 250"
NATIVE_HOSTS = {
    "x86_64-unknown-linux-gnu": ("Linux", {"x86_64"}),
    "x86_64-pc-windows-msvc": ("Windows", {"amd64", "x86_64"}),
    "x86_64-apple-darwin": ("Darwin", {"x86_64"}),
    "aarch64-apple-darwin": ("Darwin", {"arm64", "aarch64"}),
}


class Runtime:
    def __init__(self, path, digest, root, environment):
        self.path = path.resolve(strict=True)
        self.root = root
        self.environment = environment
        assert PUBLISHED.file_sha256(self.path) == digest, "Native executable did not match its verified digest"

    def __call__(self, *args, payload=None):
        run = subprocess.run(
            [str(self.path), "--require-version", "0.5.1", "--format", "json", *args],
            cwd=self.root, env=self.environment, input=json.dumps(payload) if payload is not None else "",
            text=True, encoding="utf-8", capture_output=True, timeout=100,
        )
        if run.returncode != 0:
            try:
                report = json.loads(run.stdout)
                details = {key: report[key] for key in ("scan", "host_configs", "error") if key in report}
            except (TypeError, ValueError):
                details = run.stdout[-450:]
            raise RuntimeError(f"{args[:3]} exited {run.returncode}: {run.stderr[-750:]} {details}")
        return json.loads(run.stdout)


def schema(root):
    uri = (root / ".projectatlas" / "projectatlas.db").as_uri() + "?mode=ro"
    with closing(sqlite3.connect(uri, uri=True)) as db:
        assert db.execute("PRAGMA quick_check").fetchone() == ("ok",)
        return int(db.execute("SELECT value FROM metadata WHERE key='schema_version'").fetchone()[0])


def project_state(runtime):
    queue = runtime("init", "--no-scan")["purpose_handoff"]["queue"]
    return queue["project_instance_id"], queue["active_generation"]


def approve_memory(runtime, identity):
    shared = runtime("memory", "update", "--input", "-", payload={
        "scope": "shared_context", "expected_revision": "0", "upsert": [{
            "key": "inventory", "summary": "The reviewed inventory report is under documents.",
            "review": "reviewed", "lifecycle": {"state": "current"}, "body": {"kind": "technical_context"},
        }],
    })
    assert shared["status"] == "changed"
    selectors = []
    for agent, assignment in (("storage-reader", "inventory-storage"), ("document-reader", "inventory-pages")):
        sequence = int(runtime("memory", "status")["sequence"]) + 1
        target = {"project_instance": identity, "agent_instance": agent, "assignment": f"{sequence}-{assignment}"}
        accepted = runtime("memory", "update", "--input", "-", payload={
            "scope": "assignment", "target": target, "expected_revision": "0",
            "change": {"action": "admit", "terms": {"outcome": f"Check {assignment}", "completion": "Return evidence"}},
        })
        assert accepted["status"] == "changed"
        checkpoint = runtime("memory", "update", "--input", "-", payload={
            "scope": "checkpoint", "target": target, "expected_revision": "0",
            "assignment_revision": accepted["revision"], "change": {"action": "replace", "checkpoint": {
                "progress": f"Recorded progress for {agent}", "next_action": "Read the inventory evidence",
            }},
        })
        assert checkpoint["status"] == "changed"
        selectors.append({"scope": {"view": "agent", "target": target}})
    return selectors


def read_memory(runtime, selectors):
    values = [runtime("memory", "status"), runtime("memory", "read")]
    for selector in selectors:
        values.append(runtime("memory", "read", "--input", "-", payload=selector))
    for record in values:
        record.pop("evaluated_at", None)
    return values


def verify_one(root, fixture, candidate, candidate_digest, predecessor, predecessor_digest, includes_memory):
    project = root / "project"
    native_home = root / "home"
    project.mkdir(parents=True)
    native_home.mkdir()
    git_config = native_home / "gitconfig"
    git_config.touch()
    environment = {
        key: os.environ[key] for key in ("PATH", "SystemRoot", "WINDIR", "COMSPEC", "TEMP", "TMP", "TMPDIR")
        if key in os.environ
    }
    environment.update({
        "HOME": str(native_home), "USERPROFILE": str(native_home),
        "APPDATA": str(native_home / "appdata"), "LOCALAPPDATA": str(native_home / "local"),
        "XDG_CONFIG_HOME": str(native_home / "config"), "XDG_CACHE_HOME": str(native_home / "cache"),
        "XDG_DATA_HOME": str(native_home / "data"), "PROJECTATLAS_NO_TELEMETRY": "1",
        "GIT_CONFIG_NOSYSTEM": "1", "GIT_CONFIG_GLOBAL": str(git_config),
    })
    old = Runtime(predecessor, predecessor_digest, project, environment)
    new = Runtime(candidate, candidate_digest, project, environment)
    pdf = project / FILE
    pdf.parent.mkdir()
    shutil.copyfile(fixture, pdf)
    (project / "companion.py").write_text("def inventory_source():\n    return 'inventory source remains available'\n", encoding="utf-8")
    (project / "README.md").write_text("# Inventory workspace\n", encoding="utf-8")

    assert old("init")["ok"]
    old("purpose", "set", FILE, PURPOSE)
    approved = old("summary", FILE)
    assert approved["file_purpose"] == PURPOSE and approved["file_purpose_agent_reviewed"]
    identity, old_generation = project_state(old)
    prior_schema = schema(project)
    assert prior_schema == (24 if includes_memory else 23) and old_generation >= 1, (prior_schema, old_generation)
    health = old("health", "--coverage", "--path-prefix", FILE)
    assert GAP in json.dumps(health)
    assert old("search", QUERY, "--file-pattern", FILE)["total"] == 0
    assert old("symbols", "list", "--file", FILE, "--limit", "500") == []
    assert old("search", "inventory_source", "--file-pattern", "companion.py")["total"] == 1
    selections = approve_memory(old, identity) if includes_memory else []
    old_memory = read_memory(old, selections) if includes_memory else None
    if old_memory is not None:
        assert old_memory[0]["sequence"] == "5"
        shared, = old_memory[1]["outcome"]["facts"]
        assert (shared["fact"]["key"], shared["fact"]["review"]) == ("inventory", "reviewed")
        for selector, report in zip(selections, old_memory[2:]):
            agent = selector["scope"]["target"]["agent_instance"]
            checkpoint = report["outcome"]["checkpoint"]["checkpoint"]
            assert checkpoint["progress"] == f"Recorded progress for {agent}"

    # Let the first normal watch open and upgrade the real predecessor database.
    watch = new("watch", "--once")
    assert watch["last_symbols"]["parsed"] > 0
    assert project_state(new) == (identity, old_generation + 1)
    assert schema(project) == 24
    assert PUBLISHED.file_sha256(pdf) == FIXTURE_SHA256
    summary = new("summary", FILE)
    assert summary["file_purpose"] == PURPOSE and summary["file_purpose_agent_reviewed"]
    assert GAP not in json.dumps(new("health", "--coverage", "--path-prefix", FILE))
    assert new("search", "inventory_source", "--file-pattern", "companion.py")["total"] == 1
    for pattern, mode in ((FILE, []), ("inventory.pdf", ["--regex"])):
        found = new("search", QUERY, "--file-pattern", pattern, *mode)
        assert found["total"] == 1 and found["total_is_complete"]
        assert found["document_coverage"] == {"state": "checked", "gaps": []}
        match, = found["results"]
        assert (match["path"], match["line"], match["text"]) == (FILE, 256, "Sample item 250 Storage room 3 93")
        assert found["strategy"] == "persisted-text-fallback"
    token = new("search", "Storage", "--file-pattern", "inventory.pdf", "--limit", "500")
    assert token["strategy"] == "fts5-bm25-candidates-exact-verified"
    assert token["total"] == 250 and token["total_is_complete"]
    assert token["document_coverage"] == {"state": "checked", "gaps": []}
    assert all(match["path"] == FILE for match in token["results"])
    assert any(match["line"] == 256 for match in token["results"])
    symbols = new("symbols", "list", "--file", FILE, "--limit", "500")
    assert len(symbols) == 256 and symbols[-1]["signature"] == "pdf:page=5;text-span=1648..1681"
    if includes_memory:
        assert read_memory(new, selections) == old_memory
    else:
        status = new("memory", "status")
        assert (status["project_instance"], status["sequence"]) == (identity, "0")
    repeat = new("watch", "--once")
    assert repeat["text_index"]["indexed"] == repeat["last_symbols"]["parsed"] == 0
    assert project_state(new) == (identity, old_generation + 1)
    assert PUBLISHED.file_sha256(pdf) == FIXTURE_SHA256
    return {"prior_schema": prior_schema, "result_schema": 24, "prior_generation": old_generation,
            "recovered_generation": old_generation + 1, "repeat_generation": old_generation + 1,
            "same_identity": True, "same_approved_purpose": True, "same_pdf_bytes": True,
            "recovered_symbols": len(symbols), "last_locator": symbols[-1]["signature"],
            "verified_token_hits": token["total"], "verified_exact_phrase_hits": 1,
            "old_reviewed_shared_context_and_two_checkpoints_preserved": includes_memory}


def main():
    parser = argparse.ArgumentParser(description=__doc__)
    parser.add_argument("--fixture", type=Path, required=True)
    parser.add_argument("--inputs", type=Path, required=True)
    parser.add_argument("--receipt", type=Path, required=True)
    args = parser.parse_args()
    assert PUBLISHED.file_sha256(args.fixture) == FIXTURE_SHA256
    assert not args.receipt.exists()
    expected = json.loads(args.inputs.read_text(encoding="utf-8"))
    host = {"system": platform.system(), "machine": platform.machine().lower()}
    system, machines = NATIVE_HOSTS[expected["target"]]
    assert host["system"] == system and host["machine"] in machines, (expected["target"], host)
    candidate = expected["candidate"]
    results = {}
    with tempfile.TemporaryDirectory(prefix="pdf-upgrade-", dir=args.inputs.resolve().parent) as temp:
        for name in ("published", "memory_capable"):
            upstream = expected[name]
            results[name] = verify_one(
                Path(temp) / name, args.fixture, Path(candidate["executable"]), candidate["runtime_sha256"],
                Path(upstream["executable"]), upstream["runtime_sha256"], name == "memory_capable",
            )
            print(f"Verified the {name} predecessor, exact PDF text, reviewed purpose, and no-op refresh.", flush=True)
    bindings = {key: {k: v for k, v in expected[key].items() if k != "executable"}
                for key in ("candidate", "published", "memory_capable")}
    receipt = {"artifacts": bindings, "target": expected["target"], "host": host,
               "fixture_sha256": FIXTURE_SHA256, "results": results}
    with args.receipt.open("x", encoding="utf-8", newline="\n") as out:
        json.dump(receipt, out, sort_keys=True, indent=2)
        out.write("\n")
    print("Receipt SHA256", PUBLISHED.file_sha256(args.receipt))


if __name__ == "__main__":
    main()

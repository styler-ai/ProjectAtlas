"""Exercise the native graph inputs for the Architecture multi-agent fixture."""

import argparse
import json
import os
from pathlib import Path
import subprocess
import tempfile


def require(condition, message):
    if not condition:
        raise RuntimeError(message)


def atlas(runtime, root, *args):
    result = subprocess.run(
        [runtime, "--format", "json", *args], cwd=root,
        env={**os.environ, "PROJECTATLAS_NO_TELEMETRY": "1"},
        check=True, stdout=subprocess.PIPE, timeout=60,
    )
    return json.loads(result.stdout)


def save(root, dependency):
    (root / "index.ts").write_text(
        f"import {{ work }} from './{dependency}';\nexport function run() {{ work(); }}\n",
        encoding="utf-8",
    )


def binding(runtime, root, expected):
    page = atlas(runtime, root, "symbols", "relations", "--file", "index.ts")["symbol_relations"]
    anchor = page["anchor"]["entity"]
    generation = page["generation"]
    project = anchor["key"]["project"]
    require(not page["truncated"] and anchor["generation"] == generation, "Incomplete anchor")
    imports = [row for row in page["rows"] if row["direction"] == "outbound"
               and row["relation"]["kind"]["value"] == "imports"]
    require(len(imports) == 1, "Expected one import")
    edge = imports[0]
    require(edge["relation"]["generation"] == generation, "Mixed edge generation")
    status = edge["relation"]["resolution"]["status"]
    if expected is None:
        require(status == "unresolved" and edge.get("target") is None, "Stale import retained")
        return project, generation
    require(status == "resolved", "Unresolved import")
    target = edge["target"]["entity"]
    require(target["key"]["project"] == project and
            target["generation"] == generation,
            "Mixed projects or generations")
    require(target["selector"] == {"kind": "file", "path": expected + ".ts"}, "Wrong target")
    return project, generation


def git(root, *args):
    env = {key: value for key, value in os.environ.items() if not key.startswith("GIT_")}
    env.update(GIT_CONFIG_NOSYSTEM="1", GIT_CONFIG_GLOBAL=os.devnull)
    subprocess.run(["git", "-c", "user.name=Fixture", "-c", "user.email=fixture@example.invalid",
                    *args], cwd=root, env=env, check=True, timeout=30)


def exercise(runtime, directory):
    left, right = directory / "left", directory / "right"
    left.mkdir()
    git(left, "init", "--quiet")
    for name in ("read", "write"):
        (left / f"{name}.ts").write_text("export function work() {}\n", encoding="utf-8")
    save(left, "read")
    git(left, "add", "index.ts", "read.ts", "write.ts")
    git(left, "commit", "--quiet", "-m", "Pinned architecture fixture")
    git(left, "worktree", "add", "--quiet", "--detach", str(right.resolve()))
    save(right, "write")
    for root in (left, right):
        atlas(runtime, root, "init")

    first = binding(runtime, left, "read")
    sibling = binding(runtime, right, "write")
    require(first[0] != sibling[0], "Checkout identity collision")
    save(left, "write")
    refresh = atlas(runtime, left, "watch", "--once")
    require(refresh["last_symbols"]["parsed"] > 0, "Edit did not reach the watcher")
    changed = binding(runtime, left, "write")
    require(changed[0] == first[0] and changed[1] > first[1], "Missing new publication")
    require(binding(runtime, right, "write") == sibling, "Sibling publication changed")
    save(left, "write")
    unchanged = atlas(runtime, left, "watch", "--once")
    require(unchanged["last_symbols"]["parsed"] == 0, "Reparsed identical source")
    final = binding(runtime, left, "write")
    require(final == changed, "Republished identical source")
    # The importer stays byte-identical while its target disappears and returns.
    target, renamed = left / "write.ts", left / "renamed.ts"
    target.rename(renamed)
    atlas(runtime, left, "watch", "--once")
    missing = binding(runtime, left, None)
    renamed.rename(target)
    atlas(runtime, left, "watch", "--once")
    restored = binding(runtime, left, "write")
    require(first[0] == missing[0] == restored[0] and final[1] < missing[1] < restored[1],
            "Target changes did not invalidate the original binding")
    require(binding(runtime, right, "write") == sibling, "Target change leaked to sibling")
    return {"selected_generations": [first[1], changed[1], final[1], missing[1], restored[1]],
            "sibling_generation": sibling[1], "changed_import": ["read.ts", "write.ts"]}


if __name__ == "__main__":
    parser = argparse.ArgumentParser(description=__doc__)
    parser.add_argument("runtime", type=Path)
    parser.add_argument("scratch_parent", type=Path)
    args = parser.parse_args()
    with tempfile.TemporaryDirectory(dir=args.scratch_parent) as scratch:
        print(json.dumps(exercise(args.runtime.resolve(strict=True), Path(scratch))))

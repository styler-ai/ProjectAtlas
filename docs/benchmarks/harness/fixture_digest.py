"""Hash the actual prepared source tree without traversing Git or Atlas state."""

import hashlib
import json
from pathlib import Path
import stat
import sys

OWNED_STATE = {".git", ".projectatlas"}


def fixture_digest(root: Path) -> str:
    root = root.resolve(strict=True)
    outer = hashlib.sha256()
    pending = [root]
    while pending:
        folder = pending.pop()
        for entry in sorted(folder.iterdir(), key=lambda p: p.name):
            if folder == root and entry.name in OWNED_STATE:
                continue
            mode = entry.lstat().st_mode
            relative = entry.relative_to(root).as_posix()
            if stat.S_ISDIR(mode):
                pending.append(entry)
                data = [relative, "directory"]
            elif stat.S_ISREG(mode):
                with entry.open("rb") as source:
                    digest = hashlib.file_digest(source, "sha256").hexdigest()
                data = [relative, "file", bool(mode & 0o111), digest]
            elif stat.S_ISLNK(mode):
                target = entry.resolve()
                if not target.is_relative_to(root) or any(
                    part in OWNED_STATE for part in target.relative_to(root).parts
                ):
                    raise ValueError("fixture symlink escapes the source tree")
                data = [relative, "symlink", str(entry.readlink())]
            else:
                raise ValueError("fixture contains an unsupported filesystem object")
            outer.update(json.dumps(data, ensure_ascii=True, separators=(",", ":")).encode("ascii"))
            outer.update(b"\n")
    return outer.hexdigest()


if __name__ == "__main__":
    print(fixture_digest(Path(sys.argv[1])))

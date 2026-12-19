"""Prepare isolated inputs for a Counter A/B/A run, outside all checkouts."""

import argparse
import hashlib
import json
import subprocess
from pathlib import Path

ROOT = Path(__file__).resolve().parents[1]
APP = Path("examples/ui/002-counter")
ENTRY = APP / "src/front/app.at"
PLUS = b'button "+" { onclick: () => {.count += 1} }'


def tracked_files(revision: str) -> dict[Path, bytes]:
    def git(*args):
        return subprocess.check_output(["git", *args], cwd=ROOT)

    head = git("rev-parse", "--verify", "--end-of-options", f"{revision}^{{commit}}").decode().strip()
    if revision != head:
        raise SystemExit("expected a full commit ID")
    # Git bytes keep the package's checked digests intact even on CRLF checkouts.
    names = git(
        "ls-tree", "-r", "--name-only", "-z", head, "--", APP.as_posix(), "packages/themes"
    ).decode().split("\0")
    return {Path(name): git("cat-file", "blob", f"{head}:{name}") for name in names if name}


def stage(out: Path, revision: str) -> None:
    head = subprocess.check_output(["git", "rev-parse", "HEAD"], cwd=ROOT).decode().strip()
    if revision != head:
        raise SystemExit(f"wrong revision: expected {revision}, checkout {head}")
    if not out.is_absolute() or out.resolve().is_relative_to(ROOT):
        raise SystemExit("use a fresh absolute directory outside the checkout")
    files = tracked_files(head)
    original = files[ENTRY]
    if sum(line.strip() == PLUS for line in original.splitlines()) != 1 or original.count(PLUS) != 1:
        raise SystemExit("expected exactly one active inline + handler")
    variant = original.replace(PLUS, PLUS.replace(b"+= 1", b"+= 2"), 1)
    out.mkdir(parents=True, exist_ok=False)
    record = {"revision": head, "rounds": {}}
    for name, source in [("A", original), ("B", variant), ("restored", original)]:
        hashes = {}
        for path, data in files.items():
            dest = out / name / path
            dest.parent.mkdir(parents=True, exist_ok=True)
            dest.write_bytes(source if path == ENTRY else data)
            hashes[path.as_posix()] = hashlib.sha256(dest.read_bytes()).hexdigest()
        record["rounds"][name] = hashes
        print(name, hashes[ENTRY.as_posix()], out / name / APP)
    manifest = (json.dumps(record, sort_keys=True, indent=2) + "\n").encode("utf-8")
    (out / "inputs.json").write_bytes(manifest)
    print("inputs.json SHA-256", hashlib.sha256(manifest).hexdigest())


if __name__ == "__main__":
    parser = argparse.ArgumentParser(description=__doc__)
    parser.add_argument("--out", required=True, type=Path)
    parser.add_argument("--revision", required=True)
    args = parser.parse_args()
    stage(args.out, args.revision)

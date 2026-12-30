"""Audit a captured Hello/Counter matrix. No UI or toolchain is started."""
from hashlib import sha256
import json
from pathlib import Path
import sys
import time


def read(path):
    return json.loads(path.read_bytes())


def digest(path):
    return sha256(path.read_bytes()).hexdigest()


def check(root):
    ui = Path(__file__).resolve().parents[1]
    records = {}
    for demo, package, count in (("hello", "001-helloworld", 1), ("counter", "002-counter", 13)):
        source = ui / "examples/ui" / package / "src/front/app.at"
        entry = records[demo] = {"source_sha256": digest(source)}
        reference = None
        for impl in ("aav", "aac", "aa2r"):
            name = f"{impl}-hello" if demo == "hello" else f"check-{impl}"
            test = root / "verified" / name
            window = read(test / "window.json")
            frames = [json.loads(line) for line in (test / "frames.jsonl").read_bytes().splitlines()]
            assert len(frames) == count
            assert [f["seq"] for f in frames] == list(range(count))
            assert window["events"] == [f["event"] for f in frames[1:]]
            assert window["answered"] == window["seq"] == count - 1
            assert not window["errors"] and window["frames"] > 0
            assert window["pid"] == read(test / "launched.json")["pid"]
            assert window["view"] == frames[-1]["view"]
            if demo == "hello":
                assert frames[0]["texts"] == ["Hello, World!"] and window["title"] == "Hello World"
                images = [digest(test / "hello.png")]
            else:
                clicks = read(test / "clicks.json")
                assert window["title"] == "Counter" and clicks["pid"] == window["pid"]
                assert [s["input"] for s in clicks["steps"]] == [
                    None, "+", "+", "-", "Reset", "-", "ArrowUp", "ArrowDown", "Home",
                    "Solarized", "切换明暗", "Auto", "切换明暗"]
                assert [f["model"]["count"] for f in frames] == [0, 1, 2, 1, 0, -1, 0, -1, 0, 0, 0, 0, 0]
                images = [digest(test / step["screenshot"]) for step in clicks["steps"]]
            if impl == "aav":
                rec = read(test / "run.json")
                assert rec["ok"] and rec["source_sha256"] == digest(source)
                assert digest(Path(rec["argv"][0])) == rec["aav_sha256"]
                assert window["pid"] != rec["aav_pid"]
                frontend, end, _ = (test / "aav.stdout").read_bytes().partition(b"\nEND_AST\n")
                assert end
                reference = frames, images, frontend + end
                hir = read(test / "component.json")
                entry.update(png_sha256=images, events=window["events"], av=rec["aav_sha256"])
                continue
            artifact = root / "final" / f"{impl}-{demo}"
            build = read(artifact / "build.json")
            assert build["backend"] == impl and build["profile"] == "release"
            assert digest(source) == build["source_sha256"]
            assert build["component_sha256"] == digest(artifact / "component.json")
            assert read(artifact / "component.json") == hir
            assert (frames, images, (artifact / "frontend.stdout").read_bytes()) == reference
            isolated = read(test / "isolation.json")
            assert isolated["processes"] == 1 and isolated["exit"] == 0
            assert window["pid"] == isolated["pid"]
            assert digest(Path(isolated["executable"])) == build["sha256"] == digest(Path(build["executable"]))
            assert build["app_sha256"] == digest(artifact / "project/src/app.rs")
            assert build["palettes_sha256"] == digest(artifact / "project/src/palettes.json")
            assert build["codegen_sha256"] == digest(artifact / "code/codegen.json")
            gen = read(artifact / "code/codegen.json")
            assert gen["backend"] == impl
            for cmd in gen["commands"].values():
                assert cmd["ok"] and cmd["ace_impl"] == "auto" and cmd["race_invocations"] == 0
            if impl == "aac":
                assert gen["library_sha256"] == digest(artifact / "code/ui.lib")
                assert "build" in gen["commands"]
                original = gen["source_sha256"]
            else:
                assert "emit-rust" in gen["commands"] and gen["source_sha256"] == original
            entry[impl] = dict(bytes=build["bytes"], sha256=build["sha256"], pid=window["pid"],
                               functions=len(read(artifact / "lowering.json")["functions"]))
    return records


if __name__ == "__main__":
    start = time.monotonic()
    if not __debug__:
        sys.exit("Assertions must be enabled")
    folder = Path(sys.argv[1])
    checked = check(folder)
    (folder / "matrix.json").write_text(json.dumps(checked, indent=2), encoding="utf-8")
    print(f"Matched the three paths in {time.monotonic() - start:.3f}s")

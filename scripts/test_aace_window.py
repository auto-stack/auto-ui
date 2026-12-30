"""Compare the Hello, World! client area on Windows at a fixed viewport."""
import argparse
import json
import os
from pathlib import Path
import subprocess
import sys
import time

from aace_isolated import isolated
from test_aace_click import UI, Window, wait_for, require


def run(args):
    out = args.out.resolve()
    env = dict(ICED_BACKEND="tiny-skia", AUTO_VM_WINDOW="360x210")
    if args.native:
        out.mkdir(parents=True)
        command = [args.native, "--evidence", out / "window.json", "--hold-ms", "0"]
        session = isolated(command, out, env)
    else:
        cmd = [sys.executable, "-X", "utf8", "-B", UI / "scripts/aace_hello.py",
               "--aav", args.aav, "--host", args.host, "--out", out,
               "--source", UI / "examples/ui/001-helloworld/src/front/app.at"]
        session = subprocess.Popen(cmd, env=dict(os.environ, **env))

    with session as proc:
        window = None
        try:
            receipt = wait_for(proc, lambda: json.loads((out / "launched.json").read_bytes()),
                               "Hello launch")
            require(not args.native or receipt["pid"] == proc.pid, "unexpected window process")
            window = Window(proc, receipt, activate=False)
            frame = json.loads((out / "frames.jsonl").read_bytes().splitlines()[0])
            require(frame["texts"] == ["Hello, World!"] and frame["theme"] == "Auto"
                    and frame["view"]["children"][0]["text"] == frame["texts"][0]
                    and not frame["dark"], "unexpected view")

            def capture():
                ok, image = window.capture(window.hwnd, *window.size)
                if not ok:
                    return None
                if len(image.getcolors(65536) or []) < 10:
                    return None
                return image

            snap = wait_for(proc, capture, "painted Hello text")
            snap.save(out / "hello.png")
        finally:
            if window and proc.poll() is None:
                window.check()
                window.api.PostMessageW(window.hwnd, 0x10, 0, 0)
            try:
                proc.wait(timeout=3)
            except subprocess.TimeoutExpired:
                proc.kill()
                proc.wait()
        require(proc.returncode == 0, "desktop process failed")
    result = json.loads((out / "window.json").read_bytes())
    require(result["errors"] == [] and result["frames"] > 0 and result["pid"] == window.pid
            and result["title"] == "Hello World" and result["seq"] == 0, "wrong window receipt")


if __name__ == "__main__":
    p = argparse.ArgumentParser(description=__doc__)
    p.add_argument("--out", required=True, type=Path)
    group = p.add_mutually_exclusive_group(required=True)
    group.add_argument("--aav", type=Path)
    group.add_argument("--native", type=Path)
    p.add_argument("--host", type=Path)
    a = p.parse_args()
    if bool(a.aav) != bool(a.host):
        p.error("use --aav with --host")
    t0 = time.monotonic()
    run(a)
    print(f"Hello passed in {time.monotonic()-t0:.4f}s")

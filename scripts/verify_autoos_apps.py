#!/usr/bin/env python3
"""Reusable 3-way (AAV / AAC / AA2R) build + --self-check + live X11 MCP verifier for AutoOS apps."""
from __future__ import annotations

import argparse
import json
import os
import re
import shutil
import signal
import socket
import subprocess
import sys
import tempfile
import time
import urllib.request
from pathlib import Path

AUTO_UI_TOOL = Path("/home/zpm/autostack/plan-artifacts/aace-spark/target-desktop/debug/auto-ui-tool")
SDK_DIR = Path("/home/zpm/autostack/plan-artifacts/plan-1526/sdk-v1")
FRONTEND_BIN = Path("/home/zpm/autostack/plan-artifacts/aace-spark/ui-frontend/bin/ui-frontend")
VM_SRC_DIR = Path("/home/zpm/autostack/plan-artifacts/aace-spark/aav-ui/workspace/aav_ui_recovered/src")
TARGET_DIR = Path("/home/zpm/autostack/plan-artifacts/aace-spark/target-desktop")
DEFAULT_OUT = Path("/home/zpm/autostack/plan-artifacts/aace-spark/autoos-apps")

AUTO_OS_APPS = Path("/home/zpm/autostack/.wt/live-preview/auto-os/apps")
AUTOSTACK = Path("/home/zpm/autostack")

WAVES: dict[str, list[tuple[str, Path]]] = {
    "wave1": [
        ("036-tetris", AUTO_OS_APPS / "auto-tetris"),
        ("038-minesweeper", AUTO_OS_APPS / "auto-minesweeper"),
        ("012-clock", AUTO_OS_APPS / "auto-clock"),
        ("039-syslog", AUTO_OS_APPS / "auto-syslog"),
        ("037-klondike", AUTO_OS_APPS / "auto-solitaire"),
        ("025-sys-monitor", AUTO_OS_APPS / "auto-monitor"),
    ],
    "wave2": [
        ("030-video-player", AUTO_OS_APPS / "auto-video"),
        ("020-music-player", AUTO_OS_APPS / "auto-music"),
        ("029-photo-gallery", AUTO_OS_APPS / "auto-photos"),
        ("031-paint", AUTO_OS_APPS / "auto-paint"),
        ("014-weather", AUTO_OS_APPS / "auto-weather"),
        ("017-chat", AUTO_OS_APPS / "auto-chat"),
        ("023-realworld", AUTO_OS_APPS / "auto-blog"),
        ("024-charts", AUTO_OS_APPS / "auto-charts"),
    ],
    "wave3": [
        ("028-launcher", AUTO_OS_APPS / "auto-launcher"),
        ("auto-tools", AUTOSTACK / "auto-tools"),
        ("027-file-manager", AUTO_OS_APPS / "auto-explorer"),
        ("os-config", AUTO_OS_APPS / "auto-os-config/auto"),
        ("auto-lookup", AUTOSTACK / "auto-lookup"),
        ("acs-studio", AUTO_OS_APPS / "auto-acs-studio"),
    ],
    "wave4": [
        ("026-database", AUTO_OS_APPS / "auto-database"),
        ("013-todo", AUTO_OS_APPS / "auto-todo"),
        ("auto-get", AUTO_OS_APPS / "auto-get"),
        ("015-notes", AUTO_OS_APPS / "auto-notes"),
        ("018-book-reader", AUTO_OS_APPS / "auto-reader"),
    ],
    "wave5": [
        ("auto-term", AUTO_OS_APPS / "auto-term/app"),
        ("auto-scape", AUTO_OS_APPS / "auto-scape"),
        ("jade-garden", AUTOSTACK / "auto-down/jade-garden/front/ace"),
    ],
}


def free_port() -> int:
    with socket.socket(socket.AF_INET, socket.SOCK_STREAM) as s:
        s.bind(("127.0.0.1", 0))
        return int(s.getsockname()[1])


def mcp_call(port: int, tool_name: str, arguments: dict, timeout: float = 5.0) -> dict:
    payload = json.dumps({
        "jsonrpc": "2.0",
        "id": 1,
        "method": "tools/call",
        "params": {"name": tool_name, "arguments": arguments},
    }).encode("utf-8")
    req = urllib.request.Request(
        f"http://127.0.0.1:{port}/mcp",
        data=payload,
        headers={"Content-Type": "application/json"},
        method="POST",
    )
    with urllib.request.urlopen(req, timeout=timeout) as resp:
        return json.loads(resp.read().decode("utf-8"))


def parse_snapshot_text(resp: dict) -> str:
    content = resp.get("result", {}).get("content", [])
    if not content:
        return ""
    return str(content[0].get("text", ""))


NODE_RE = re.compile(r'^\s*(\w+)\s+#(vnode_\d+)(?:\s+"([^"]*)")?', re.M)


def collect_nodes(text: str, out_buttons: list[dict], counts: list[int], texts: list[str]):
    if not isinstance(text, str) or "tree:" not in text:
        return
    for kind, eid, label in NODE_RE.findall(text):
        counts[0] += 1
        k = kind.lower()
        lbl = label or ""
        if lbl:
            texts.append(lbl)
        if k in ("button", "tab", "checkbox", "toggle", "switch"):
            out_buttons.append({"id": eid, "label": lbl, "role": k})


def pick_safe_button(buttons: list[dict]) -> dict | None:
    unsafe = ("exit", "quit", "close", "shutdown", "power", "delete", "clear all", "退出", "关闭", "关机", "清空")
    for b in buttons:
        low = b["label"].lower()
        if any(u in low for u in unsafe):
            continue
        if b["label"].strip():
            return b
    for b in buttons:
        low = b["label"].lower()
        if not any(u in low for u in unsafe):
            return b
    return None


def run_build(app_dir: Path, backend: str, out_dir: Path, profile: str, jobs: int, reuse: bool = False) -> dict:
    if reuse and (out_dir / "bin").exists():
        bins = [b for b in (out_dir / "bin").glob("*") if b.is_file() and os.access(b, os.X_OK)]
        if bins:
            exe = str(bins[0])
            size_mib = round(Path(exe).stat().st_size / (1024 * 1024), 2)
            return {"ok": True, "build_sec": 0.0, "executable": exe, "size_mib": size_mib, "reused": True}
    cmd = [
        "nice", "-n", "5",
        str(AUTO_UI_TOOL), "aace-desktop", "build", str(app_dir),
        "--backend", backend,
        "--profile", profile,
        "--out", str(out_dir),
        "--sdk", str(SDK_DIR),
        "--frontend", str(FRONTEND_BIN),
        "--target", str(TARGET_DIR),
        "--jobs", str(jobs),
        "--json",
    ]
    if backend == "aav":
        cmd.extend(["--vm-src", str(VM_SRC_DIR)])
    t0 = time.monotonic()
    try:
        p = subprocess.run(cmd, capture_output=True, text=True, timeout=1200)
    except subprocess.TimeoutExpired:
        dt = round(time.monotonic() - t0, 2)
        return {"ok": False, "build_sec": dt, "error": f"build timed out after {dt}s"}
    dt = round(time.monotonic() - t0, 2)
    if p.returncode != 0:
        return {
            "ok": False,
            "build_sec": dt,
            "error": (p.stderr or p.stdout or f"exit {p.returncode}")[-1200:],
        }
    info = {}
    for line in reversed(p.stdout.splitlines()):
        line = line.strip()
        if line.startswith("{") and line.endswith("}"):
            try:
                info = json.loads(line)
                break
            except Exception:
                pass
    exe = info.get("executable")
    if not exe:
        bins = list((out_dir / "bin").glob("*")) if (out_dir / "bin").exists() else []
        bins = [b for b in bins if b.is_file() and os.access(b, os.X_OK)]
        exe = str(bins[0]) if bins else ""
    size_mib = round(Path(exe).stat().st_size / (1024 * 1024), 2) if exe and Path(exe).exists() else 0.0
    return {
        "ok": bool(exe and Path(exe).exists()),
        "build_sec": dt,
        "executable": exe,
        "size_mib": size_mib,
    }


def run_self_check(exe: str, tmp_dir: Path) -> dict:
    env = os.environ.copy()
    env["AUTO_VM_STORAGE_FILE"] = str(tmp_dir / "selfcheck_storage.json")
    t0 = time.monotonic()
    p = subprocess.run([exe, "--self-check"], env=env, capture_output=True, text=True, timeout=45)
    dt_ms = int((time.monotonic() - t0) * 1000)
    return {
        "ok": p.returncode == 0,
        "ms": dt_ms,
        "code": p.returncode,
        "stderr": p.stderr.strip()[-400:] if p.returncode != 0 else "",
    }


def run_live_x11(name: str, backend: str, exe: str, shot_dir: Path, tmp_dir: Path) -> dict:
    port = free_port()
    env = os.environ.copy()
    env.setdefault("DISPLAY", ":1")
    env.setdefault("VK_ICD_FILENAMES", "/usr/share/vulkan/icd.d/lvp_icd.json")
    env["AUTOUI_MCP_PORT"] = str(port)
    env["AUTO_VM_WINDOW"] = "1280x720"
    env["AUTO_VM_STORAGE_FILE"] = str(tmp_dir / "live_storage.json")
    env["AUTOUI_SCREENSHOT_DIR"] = str(shot_dir)

    t0 = time.monotonic()
    proc = subprocess.Popen(
        [exe],
        env=env,
        stdout=subprocess.PIPE,
        stderr=subprocess.PIPE,
        text=True,
        cwd=str(shot_dir),
    )
    res: dict = {"ok": False, "port": port}
    try:
        snap1 = None
        ready_ms = 0
        deadline = time.monotonic() + 20.0
        while time.monotonic() < deadline:
            if proc.poll() is not None:
                res["error"] = f"exited early code={proc.returncode}"
                break
            try:
                raw = mcp_call(port, "autoui_snapshot", {"mode": "rendered"}, timeout=2.5)
                parsed = parse_snapshot_text(raw)
                btns: list[dict] = []
                cnt = [0]
                txts: list[str] = []
                collect_nodes(parsed, btns, cnt, txts)
                if cnt[0] > 0:
                    snap1 = (parsed, btns, cnt[0], txts)
                    ready_ms = int((time.monotonic() - t0) * 1000)
                    break
            except Exception:
                pass
            time.sleep(0.2)

        if snap1 is None:
            res.setdefault("error", "MCP snapshot timeout or 0 rendered nodes")
            return res

        parsed1, btns1, count1, txts1 = snap1
        res["ready_ms"] = ready_ms
        res["nodes"] = count1
        res["buttons"] = len(btns1)
        res["sample_text"] = " | ".join(txts1[:6])[:160]

        # Take screenshot
        shot_name = f"{name}_{backend}"
        try:
            sresp = mcp_call(port, "autoui_screenshot", {"name": shot_name, "baseline": True}, timeout=8.0)
            stxt = parse_snapshot_text(sresp)
            res["screenshot_reply"] = stxt[:200]
            expected_png = shot_dir / "tests" / "screenshots" / f"{shot_name}.png"
            if expected_png.is_file():
                raw_png = expected_png.read_bytes()
                if raw_png.startswith(b"\x89PNG\r\n\x1a\n") and len(raw_png) > 1024:
                    dest = shot_dir / f"{shot_name}.png"
                    shutil.copy2(expected_png, dest)
                    res["screenshot"] = str(dest)
                    res["screenshot_bytes"] = len(raw_png)
        except Exception as e:
            res["screenshot_error"] = str(e)

        # Interactive click test
        btn = pick_safe_button(btns1)
        if btn is not None:
            res["clicked"] = f"{btn['id']}({btn['label'][:24]})"
            try:
                mcp_call(port, "autoui_action", {"element_id": btn["id"], "action": "press"}, timeout=4.0)
                time.sleep(0.35)
                raw2 = mcp_call(port, "autoui_snapshot", {"mode": "rendered"}, timeout=3.0)
                parsed2 = parse_snapshot_text(raw2)
                btns2: list[dict] = []
                cnt2 = [0]
                txts2: list[str] = []
                collect_nodes(parsed2, btns2, cnt2, txts2)
                res["post_click_nodes"] = cnt2[0]
                res["ui_changed"] = (txts2 != txts1) or (cnt2[0] != count1)
                res["click_ok"] = cnt2[0] > 0 and proc.poll() is None
            except Exception as e:
                res["click_ok"] = False
                res["click_error"] = str(e)
        else:
            res["clicked"] = "none"
            res["click_ok"] = True

        res["ok"] = bool(count1 > 0 and res.get("click_ok", False) and proc.poll() is None)
        return res
    finally:
        if proc.poll() is None:
            proc.send_signal(signal.SIGTERM)
            try:
                proc.wait(timeout=3.0)
            except subprocess.TimeoutExpired:
                proc.kill()
                proc.wait(timeout=2.0)
        try:
            _, err = proc.communicate(timeout=1.0)
            if "panicked at" in (err or ""):
                res["panic"] = err[-500:]
                res["ok"] = False
        except Exception:
            pass


def main() -> int:
    ap = argparse.ArgumentParser()
    ap.add_argument("--wave", choices=sorted(WAVES.keys()), help="Predefined wave to verify")
    ap.add_argument("--app", action="append", default=[], help="Specific app spec name=path (repeatable)")
    ap.add_argument("--backends", default="aav,aac,aa2r", help="Comma-separated backends")
    ap.add_argument("--profile", default="standard", choices=["standard", "compact"])
    ap.add_argument("--jobs", type=int, default=4)
    ap.add_argument("--out", type=Path, default=DEFAULT_OUT)
    ap.add_argument("--reuse", action="store_true", help="Reuse already-built binaries in --out")
    ap.add_argument("--skip-x11", action="store_true")
    args = ap.parse_args()

    apps: list[tuple[str, Path]] = []
    if args.wave:
        apps.extend(WAVES[args.wave])
    for spec in args.app:
        if "=" in spec:
            n, p = spec.split("=", 1)
            apps.append((n, Path(p)))
        else:
            # lookup by name across all waves
            found = None
            for wlist in WAVES.values():
                for n, p in wlist:
                    if n == spec:
                        found = (n, p)
                        break
            if not found:
                raise SystemExit(f"Unknown app: {spec}")
            apps.append(found)
    if not apps:
        raise SystemExit("Specify --wave or --app")

    backends = [b.strip() for b in args.backends.split(",") if b.strip()]
    wave_tag = args.wave or "custom"
    root_out = args.out / wave_tag
    shot_dir = root_out / "screenshots"
    shot_dir.mkdir(parents=True, exist_ok=True)

    report = {"wave": wave_tag, "profile": args.profile, "backends": backends, "apps": {}}
    all_ok = True
    for name, app_dir in apps:
        report["apps"][name] = {"path": str(app_dir), "results": {}}
        for backend in backends:
            out_dir = root_out / "builds" / name / backend
            print(f"\n=== [{name}] backend={backend} profile={args.profile} ===", flush=True)
            b = run_build(app_dir, backend, out_dir, args.profile, args.jobs, reuse=args.reuse)
            entry = {"build": b}
            if b["ok"]:
                with tempfile.TemporaryDirectory(prefix=f"aace_{name}_{backend}_") as td:
                    td_path = Path(td)
                    sc = run_self_check(b["executable"], td_path)
                    entry["self_check"] = sc
                    if sc["ok"] and not args.skip_x11:
                        x11 = run_live_x11(name, backend, b["executable"], shot_dir, td_path)
                        entry["x11"] = x11
                    else:
                        x11 = {"ok": sc["ok"]}
            else:
                sc = {"ok": False}
                x11 = {"ok": False}
            ok = bool(b["ok"] and sc["ok"] and (args.skip_x11 or x11.get("ok")))
            entry["ok"] = ok
            if not ok:
                all_ok = False
            report["apps"][name]["results"][backend] = entry
            status = "PASS" if ok else "FAIL"
            extra = ""
            if b["ok"]:
                extra += f" build={b['build_sec']}s size={b['size_mib']}MiB sc={'OK' if sc['ok'] else 'FAIL'}"
                if not args.skip_x11 and "x11" in entry:
                    x = entry["x11"]
                    extra += f" x11={'OK' if x.get('ok') else 'FAIL'}(ready={x.get('ready_ms','-')}ms nodes={x.get('nodes','-')} click={x.get('clicked','-')} changed={x.get('ui_changed','-')})"
            else:
                extra += f" err={b.get('error', '').splitlines()[-1] if b.get('error') else '?'}"
            print(f"[{status}] {name:18s} {backend:4s}{extra}", flush=True)

    rep_path = root_out / "report.json"
    rep_path.write_text(json.dumps(report, indent=2, ensure_ascii=False), encoding="utf-8")
    print(f"\nSaved report to {rep_path}", flush=True)
    return 0 if all_ok else 1


if __name__ == "__main__":
    raise SystemExit(main())

"""PLAN-136 AC-04: real-window evidence that a closed sheet returns the focus to its trigger.

Runs the Iced window on the parity demo's ``/sheet`` page with real input and
captures five states, then verifies each closed capture against the fresh one:

  fresh           nothing pressed
  open            trigger clicked (control: the scrim must be up)
  close-overlay   open, then a click on the scrim
  close-esc       open, pointer parked on the margin, then Escape (VK 27)
  close-x         open, then a click on the panel's close button

A closed capture passes when every pixel that differs from the fresh page lies
inside one hollow rectangle around the trigger (the 2px ring drawn by
``focus_target``, ~76x48 logical around the 68x40 outline button) and the
interior of that rectangle is unchanged. A closed page without focus is
byte-identical to the fresh page, so a missing focus return fails the "ring
present" check instead of passing silently.

    python focus_return.py --exe <window.exe> --demo <demo dir> --out <dir> [--light] [--posted]
"""

import argparse
import json
import os
import subprocess
import sys
import warnings

from PIL import Image, ImageChops

warnings.filterwarnings("ignore", category=DeprecationWarning)

HERE = os.path.dirname(os.path.abspath(__file__))
# Logical client coords at 1600x1100: the "Open" trigger in the preview card, the
# panel's close button (PLAN-132's capture-sheet-open.ps1 uses the same points),
# and a scrim point far from both the panel (right 384px) and the trigger.
TRIGGER = (800, 632)
CLOSE_X = (1562, 38)
SCRIM = (400, 900)
ESCAPE_VK = 27
TOLERANCE = 2


def capture(exe, app_at, out, theme, steps):
    env = dict(os.environ, MSYS_NO_PATHCONV="1", PYTHONIOENCODING="utf-8")
    args = [sys.executable, os.path.join(HERE, "capture_window.py"), exe, "--out", out,
            f"--{theme}", "--size", "1600x1100", "--project", app_at,
            "--hold-ms", "20000", "--settle-ms", "2500", "--script", "3:navigate:/sheet"]
    for step in steps:
        args += ["--step", step]
    result = subprocess.run(args, capture_output=True, text=True, env=env, timeout=180)
    skipped = "skipped" in result.stderr
    return result.returncode == 0 and os.path.exists(out) and not skipped, result.stderr[-400:]


def channel_delta(a, b):
    return ImageChops.difference(a, b).convert("L").point(lambda v: 255 if v > TOLERANCE else 0)


def count(mask):
    return sum(1 for v in mask.getdata() if v)


def ring_around_trigger(fresh, closed, scale):
    """Return (ok, details): differing pixels form one hollow ring around the trigger."""
    mask = channel_delta(fresh, closed)
    bbox = mask.getbbox()
    if bbox is None:
        return False, {"ring": "none: the closed page is byte-identical to the fresh page"}
    left, top, right, bottom = bbox
    cx, cy = TRIGGER[0] * scale, TRIGGER[1] * scale
    width, height = right - left, bottom - top
    around_trigger = left < cx < right and top < cy < bottom
    # The outline trigger is ~68x40 logical; the 2px ring sits 2px outside it.
    plausible = 60 * scale <= width <= 120 * scale and 36 * scale <= height <= 80 * scale
    # Hollow: the interior (inset past the 2px line) carries no difference.
    ring_px = 2 * scale
    inner = (left + 2 * ring_px, top + 2 * ring_px, right - 2 * ring_px, bottom - 2 * ring_px)
    interior_diff = count(mask.crop(inner))
    ring_pixels = count(mask)
    perimeter = 2 * (width + height) * ring_px
    hollow = interior_diff == 0 and ring_pixels >= perimeter // 2
    return around_trigger and plausible and hollow, {
        "bbox_physical": [left, top, right, bottom],
        "size_logical": [width // scale, height // scale],
        "differing_pixels": ring_pixels,
        "interior_differing_pixels": interior_diff,
        "around_trigger": around_trigger,
        "plausible_size": plausible,
        "hollow": hollow,
    }


def scrim_up(fresh, opened, scale):
    """The open scrim dims the page under it (spec: text luminance 249 -> 125):
    the Properties table rows are plain page pixels when the sheet is closed."""
    box = (0, 950 * scale, 600 * scale, 1080 * scale)
    return count(channel_delta(fresh.crop(box), opened.crop(box))) > 0.2 * (box[2] - box[0]) * (box[3] - box[1])


def main():
    ap = argparse.ArgumentParser()
    ap.add_argument("--exe", required=True)
    ap.add_argument("--demo", required=True)
    ap.add_argument("--out", required=True)
    ap.add_argument("--light", action="store_true")
    ap.add_argument("--posted", action="store_true",
                    help="post mouse/key messages to the window instead of global real input")
    args = ap.parse_args()
    # The window resolves paths against its own directory: hand it absolute ones.
    args.exe = os.path.abspath(args.exe)
    args.demo = os.path.abspath(args.demo)
    theme = "light" if args.light else "dark"
    os.makedirs(args.out, exist_ok=True)
    app_at = os.path.join(args.demo, "src", "front", "app.at")
    tap, key = ("pclick", "pkey") if args.posted else ("tap", "key")
    # The first real click on a just-activated window is often swallowed by the
    # activation itself: every flow opens with a click on the page corner, where
    # no control lives (harmless while the sheet is still closed).
    activate = f"{tap}:2,2"
    open_it = [activate, "wait:800", f"{tap}:{TRIGGER[0]},{TRIGGER[1]}", "wait:1500"]
    runs = {
        "fresh": [],
        "open": open_it,
        "close-overlay": open_it + [f"{tap}:{SCRIM[0]},{SCRIM[1]}"],
        # Escape leaves the pointer where the click put it (on the trigger): park
        # it on the margin first, or the hover look masks the ring's hollow test.
        "close-esc": open_it + ["park:10,1000", f"{key}:{ESCAPE_VK}"],
        "close-x": open_it + [f"{tap}:{CLOSE_X[0]},{CLOSE_X[1]}"],
    }
    summary = {"theme": theme, "input": "posted" if args.posted else "real", "captures": {}, "verdicts": {}}
    ok_all = True
    for name, steps in runs.items():
        path = os.path.join(args.out, f"{name}-{theme}.png")
        ok, stderr = capture(args.exe, app_at, path, theme, steps)
        if not ok:
            summary["verdicts"][name] = {"ok": False, "error": stderr}
            ok_all = False
            continue
        summary["captures"][name] = {"steps": steps, "path": path}
    fresh_path = os.path.join(args.out, f"fresh-{theme}.png")
    if not os.path.exists(fresh_path):
        summary["ok"] = False
        print("fresh capture missing")
        sys.exit(1)
    fresh = Image.open(fresh_path).convert("RGB")
    scale = fresh.size[0] // 1600
    opened_path = os.path.join(args.out, f"open-{theme}.png")
    if os.path.exists(opened_path):
        up = scrim_up(fresh, Image.open(opened_path).convert("RGB"), scale)
        summary["verdicts"]["open"] = {"ok": up, "scrim_up": up}
        ok_all &= up
    for name in ("close-overlay", "close-esc", "close-x"):
        path = os.path.join(args.out, f"{name}-{theme}.png")
        if not os.path.exists(path):
            continue
        ok, details = ring_around_trigger(fresh, Image.open(path).convert("RGB"), scale)
        summary["verdicts"][name] = {"ok": ok, **details}
        ok_all &= ok
    summary["ok"] = ok_all
    with open(os.path.join(args.out, f"summary-{theme}.json"), "w", encoding="utf-8", newline="\n") as handle:
        json.dump(summary, handle, indent=2, ensure_ascii=False)
    for name, verdict in summary["verdicts"].items():
        print(f"{name}: {'ok' if verdict.get('ok') else 'FAIL'} "
              f"{json.dumps({k: v for k, v in verdict.items() if k != 'ok'}, ensure_ascii=False)}")
    sys.exit(0 if ok_all else 1)


if __name__ == "__main__":
    main()

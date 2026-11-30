"""PLAN-132 rerun entry: shoot the same-source demo on both ends and build the parity report.

usage: python shoot.py --demo <examples/ui/ace-base-style-parity> --window-exe <ace_node_desktop_window.exe>
                       --tool-exe <auto-ui-tool.exe> --out <dir> [--only iced|vue|report] [--npm-install]

Steps (all idempotent):
  iced    root and /sheet pages, dark and light, 1600x1100 logical each (capture_window.py)
  vue     generate the Vue project with the real tool (framed protocol, AUTO_UI_ACE_VUE=1),
          vite build, then the same four shots in headless Edge/Chrome (vue_build.py, vue_shot.mjs)
  report  stitch Vue (left) / Iced (right) and write the difference table (parity_report.py)

Output: <out>/iced-*.png, <out>/vue-*.png, <out>/report/*, <out>/identity.json
(exe and demo SHA-256, browser, sizes). Needs Python with Pillow, Node with
Playwright (see vue_shot.mjs for where it is looked up) and an npm install in
the generated project (pass --npm-install once).
"""
import argparse
import hashlib
import json
import os
import shutil
import subprocess
import sys

HERE = os.path.dirname(os.path.abspath(__file__))


def sha256(path):
    digest = hashlib.sha256()
    with open(path, "rb") as handle:
        for block in iter(lambda: handle.read(1 << 20), b""):
            digest.update(block)
    return digest.hexdigest()


def which(name):
    found = shutil.which(name)
    if not found:
        raise SystemExit(f"{name} is not on PATH")
    return found


def run(args, **kwargs):
    print("+", " ".join(str(a) for a in args), flush=True)
    return subprocess.run([str(a) for a in args], check=True, **kwargs)


def main():
    parser = argparse.ArgumentParser()
    parser.add_argument("--demo", required=True)
    parser.add_argument("--window-exe", required=True)
    parser.add_argument("--tool-exe", required=True)
    parser.add_argument("--out", required=True)
    parser.add_argument("--size", default="1600x1100", help="logical viewport for both ends")
    parser.add_argument("--only", action="append", choices=["iced", "vue", "report"], default=None)
    parser.add_argument("--npm-install", action="store_true")
    parser.add_argument("--playwright", default=None, help="path to playwright/index.mjs (else PARITY_PLAYWRIGHT or sibling auto-lang)")
    args = parser.parse_args()
    steps = set(args.only or ["iced", "vue", "report"])
    out = os.path.abspath(args.out)
    os.makedirs(out, exist_ok=True)
    demo = os.path.abspath(args.demo)
    app_at = os.path.join(demo, "src", "front", "app.at")
    width, height = (int(v) for v in args.size.split("x"))
    py = sys.executable
    env = dict(os.environ, MSYS_NO_PATHCONV="1", PYTHONIOENCODING="utf-8")
    if args.playwright:
        env["PARITY_PLAYWRIGHT"] = args.playwright

    if "iced" in steps:
        for theme in ("dark", "light"):
            for page in ("root", "sheet"):
                nav = ["--script", "3:navigate:/sheet"] if page == "sheet" else []
                run([py, os.path.join(HERE, "capture_window.py"), os.path.abspath(args.window_exe),
                     "--out", os.path.join(out, f"iced-{page}-{theme}.png"), f"--{theme}", "--size", args.size,
                     "--project", app_at, "--hold-ms", "7000", "--settle-ms", "2500", *nav], env=env)

    if "vue" in steps:
        project = os.path.join(out, "vue-project")
        source = os.path.join(project, "src")
        if os.path.isdir(source):
            shutil.rmtree(source)
        shutil.copytree(os.path.join(demo, "src"), source)
        shutil.copy(os.path.join(demo, "pac.at"), project)
        run([py, os.path.join(HERE, "vue_build.py"), os.path.abspath(args.tool_exe), project.replace("\\", "/"), "--no-build"], env=env)
        front = os.path.join(project, "gen", "front", "vue")
        if args.npm_install:
            run([which("npm"), "install", "--no-audit", "--no-fund"], cwd=front, env=env)
        run([which("npx"), "vite", "build"], cwd=front, env=env)
        dist = os.path.join(front, "dist")
        for theme in ("dark", "light"):
            for page, route in (("root", "/"), ("sheet", "/#/sheet")):
                run([which("node"), os.path.join(HERE, "vue_shot.mjs"), dist.replace("\\", "/"),
                     os.path.join(out, f"vue-{page}-{theme}.png").replace("\\", "/"), route, theme], env=env)

    if "report" in steps:
        sets = []
        for theme in ("dark", "light"):
            pairs = [os.path.join(out, f"vue-root-{theme}.png"), os.path.join(out, f"iced-root-{theme}.png")]
            if all(os.path.exists(p) for p in pairs):
                sets += ["--set", f"root-{theme}=" + ",".join(p.replace("\\", "/") for p in pairs)]
            pairs = [os.path.join(out, f"vue-sheet-{theme}.png"), os.path.join(out, f"iced-sheet-{theme}.png")]
            if all(os.path.exists(p) for p in pairs):
                sets += ["--set", f"sheet-{theme}=" + ",".join(p.replace("\\", "/") for p in pairs)]
        run([py, os.path.join(HERE, "parity_report.py"), "--out", os.path.join(out, "report"), *sets], env=env)

    sources = {}
    for root, _, files in os.walk(os.path.join(demo, "src")):
        for name in files:
            if name.endswith(".at"):
                path = os.path.join(root, name)
                sources[os.path.relpath(path, demo).replace("\\", "/")] = sha256(path)
    identity = {
        "demo": demo,
        "demo_sources_sha256": sources,
        "window_exe_sha256": sha256(args.window_exe) if os.path.exists(args.window_exe) else None,
        "tool_exe_sha256": sha256(args.tool_exe) if os.path.exists(args.tool_exe) else None,
        "logical_viewport": [width, height],
        "captures": {},
    }
    for name in sorted(os.listdir(out)):
        if name.endswith(".png"):
            path = os.path.join(out, name)
            from PIL import Image
            with Image.open(path) as image:
                identity["captures"][name] = {"size": list(image.size), "sha256": sha256(path)}
    with open(os.path.join(out, "identity.json"), "w", encoding="utf-8", newline="\n") as handle:
        json.dump(identity, handle, indent=2, ensure_ascii=False)
    print("done:", out)


if __name__ == "__main__":
    main()

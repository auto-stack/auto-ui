#!/usr/bin/env python3
"""PLAN-037 T-02 / PLAN-128 T-04: 016-calendar VM regression entry.

Starts `auto run -r vm`, drives the real calendar via AutoUI MCP. Since
PLAN-128 the month grid, month navigation and date selection come from the
formal DatePicker package (packages/date-picker); the app keeps the held
date / today / theme and confirms through `revision`:
  C1 boot: DatePicker month grid renders (weekday headers + day cells + Selected line);
  C2 pick day: day click drafts, 应用 commits, store.selected_date updates;
  C3 month nav: 下一月/上一月 move the package view month, selection preserved;
  C4 Today: selected_date becomes today;
  C5 PLAN-037 theme: family/mode round-trip (fixture channel) preserves
     selected_date (换肤不改变日期/选中/事件);
  C6 settings popup Dark/Light buttons still drive dark_mode under the
     design binding.

Usage: AUTO_BIN=<auto> AUTO_UI_TOOL_BIN=<tool> python test_016_vm.py
"""
import json
import os
import socket
import subprocess
import sys
import time
import urllib.request


def pick_free_port() -> int:
    with socket.socket(socket.AF_INET, socket.SOCK_STREAM) as s:
        s.bind(('127.0.0.1', 0))
        return s.getsockname()[1]


class Mcp:
    def __init__(self, port: int):
        self.url = f"http://127.0.0.1:{port}/mcp"
        self._id = 1

    def call(self, tool, args=None):
        req = {"jsonrpc": "2.0", "id": self._id, "method": "tools/call",
               "params": {"name": tool, "arguments": args or {}}}
        self._id += 1
        r = urllib.request.Request(self.url, data=json.dumps(req).encode(),
                                   headers={"Content-Type": "application/json"})
        res = json.loads(urllib.request.urlopen(r, timeout=15).read())
        if "error" in res:
            raise RuntimeError(f"{tool}: {res['error']}")
        c = res.get("result", {}).get("content", [{}])
        return c[0].get("text", "") if c else ""

    def state(self, *fields):
        t = self.call("autoui_state", {"fields": list(fields)})
        out = {}
        for l in t.splitlines():
            if ":" not in l or l.strip().startswith("State"):
                continue
            k, v = l.split(":", 1)
            v = v.strip()
            for suf in (" (str)", " (int)", " (float)", " (bool)"):
                if v.endswith(suf):
                    v = v[: -len(suf)]
                    break
            out[k.strip()] = v
        return out

    def snapshot(self):
        return self.call("autoui_snapshot")

    def press(self, label):
        """Press the rendered button whose label is `label` or `<label><PUA><title>`.

        Package buttons render as `<icon><PUA><title>` (e.g. `chevron-right下一月`)
        and day cells as `<day><PUA><YYYY-MM-DD>`; the private-use separator
        U+EE03 is inserted by the native view builder before the title."""
        snap = self.snapshot()
        pua = chr(0xEE03)
        current_id = None
        for line in snap.splitlines():
            for token in line.split():
                if token.startswith("#aura_") or token.startswith("#vnode_"):
                    current_id = token.rstrip(":,{").lstrip("#")
            quoted = [piece for part in line.split('"')[1::2] for piece in part.split(pua)]
            if current_id and "button" in line and label in quoted:
                r = self.call("autoui_action", {"element_id": current_id, "action": "press"})
                if "status: ok" not in r:
                    raise AssertionError(f"press {label!r}: {r[:200]}")
                return
        raise AssertionError(f"press {label!r}: no button with that label")

    def fixture(self, **state):
        return self.call("autoui_fixture", {"schema_version": 1, "state": state})

    def find_button_id(self, label):
        """Find the element id of a button whose rendered text contains label."""
        snap = self.snapshot()
        current_id = None
        for line in snap.splitlines():
            for token in line.split():
                if token.startswith("#aura_") or token.startswith("#vnode_"):
                    current_id = token.rstrip(":,{").lstrip("#")
            if current_id and label in line and "button" in line.lower():
                return current_id
        return None


def main():
    root = os.path.abspath(os.path.join(os.path.dirname(__file__), "../../../../"))
    auto_bin = os.environ.get("AUTO_BIN") or os.path.join(root, "target/debug/auto.exe")
    app_dir = os.path.abspath(os.path.join(os.path.dirname(__file__), "../"))

    port = pick_free_port()
    env = dict(os.environ, AUTOUI_MCP_PORT=str(port), AUTOUI_TEST_FIXTURES="1")
    print(f"[*] Starting 016 VM on MCP port {port}...")
    proc = subprocess.Popen([auto_bin, "run", "-r", "vm"], cwd=app_dir, env=env,
                            stdout=subprocess.DEVNULL, stderr=subprocess.STDOUT)

    failures = []
    ck = []

    def check(name, cond, detail=""):
        ck.append((name, bool(cond)))
        print(f"  {'PASS' if cond else 'FAIL'}  {name}  {str(detail)[:140]}")
        if not cond:
            failures.append(name)

    try:
        mcp = Mcp(port)
        ready = False
        for _ in range(40):
            time.sleep(1)
            try:
                if mcp.state("selected_date"):
                    ready = True
                    break
            except Exception:
                pass
        if not ready:
            print("[-] MCP/app not ready", file=sys.stderr)
            sys.exit(1)
        time.sleep(0.5)

        # C1 boot: grid + selected line render.
        snap = mcp.snapshot()
        check("C1 weekday headers render", all(f'"{d}"' in snap for d in ("日", "一", "二")), snap[:120])
        check("C1 Selected line renders", "Selected:" in snap)
        check("C1 package view month renders", "2026年6月" in snap)

        s = mcp.state("selected_date", "today")
        sel0 = s.get("selected_date")
        check("C1 store state readable", bool(sel0 and s.get("today")), s)

        # C2 pick day 15: day click drafts, 应用 commits to the store.
        mcp.press("15")
        time.sleep(0.3)
        s = mcp.state("selected_date")
        check("C2 day click only drafts (store unchanged)", s.get("selected_date") == sel0, s)
        mcp.press("应用")
        time.sleep(0.5)
        s = mcp.state("selected_date", "revision")
        sel15 = s.get("selected_date", "")
        check("C2 应用 commits the picked day", "-15" in sel15, sel15)

        # C3 month nav lives in the package; selection stays with the app.
        mcp.press("下一月")
        time.sleep(0.4)
        check("C3 下一月 advances the view month", "2026年7月" in mcp.snapshot())
        s = mcp.state("selected_date")
        check("C3 selection preserved across month nav", s.get("selected_date") == sel15,
              f"{sel15} -> {s.get('selected_date')}")
        mcp.press("上一月")
        time.sleep(0.4)
        check("C3 上一月 returns", "2026年6月" in mcp.snapshot())

        # C5 PLAN-037: theme round-trip preserves the held date.
        mcp.fixture(theme_name="Solarized", dark_mode=True)
        time.sleep(0.6)
        s = mcp.state("theme_name", "dark_mode", "selected_date")
        check("C5 fixture switches to Solarized/dark",
              s.get("theme_name") == '"Solarized"' and s.get("dark_mode") == "true", s)
        check("C5 selection preserved across theme switch",
              s.get("selected_date") == sel15, s.get("selected_date"))
        snap = mcp.snapshot()
        check("C5 grid still renders under Solarized/dark", "Selected:" in snap and "2026年6月" in snap)

        for fam in ("Solarized", "Auto"):
            for dm in (False, True):
                mcp.fixture(theme_name=fam, dark_mode=dm)
                time.sleep(0.4)
        s = mcp.state("theme_name", "dark_mode", "selected_date")
        check("C5 2x2 round-trip applied (Auto/dark final)",
              s.get("theme_name") == '"Auto"' and s.get("dark_mode") == "true", s)
        check("C5 selection preserved after round-trip", s.get("selected_date") == sel15,
              s.get("selected_date"))

        # C6 settings popup Dark/Light still drive the mode.
        mcp.press("⚙ Settings")
        time.sleep(0.4)
        dark_btn = mcp.find_button_id("Dark")
        if dark_btn:
            mcp.call("autoui_action", {"element_id": dark_btn, "action": "press"})
            time.sleep(0.5)
            s = mcp.state("dark_mode")
            check("C6 settings Dark button sets dark_mode", s.get("dark_mode") == "true", s)
        else:
            check("C6 settings Dark button found", False)
        light_btn = mcp.find_button_id("Light")
        if light_btn:
            mcp.call("autoui_action", {"element_id": light_btn, "action": "press"})
            time.sleep(0.5)
            s = mcp.state("dark_mode")
            check("C6 settings Light button clears dark_mode", s.get("dark_mode") == "false", s)
        else:
            check("C6 settings Light button found", False)

        # C4 Today: selected_date becomes today.
        mcp.press("Today")
        time.sleep(0.4)
        s = mcp.state("selected_date", "today")
        today = (s.get("today") or "").strip('"')
        check("C4 Today selects today", s.get("selected_date") == f'"{today}"',
              f"selected={s.get('selected_date')} today={today}")

    finally:
        proc.terminate()
        try:
            proc.wait(timeout=5)
        except subprocess.TimeoutExpired:
            proc.kill()

    passed = sum(1 for _, ok in ck if ok)
    print(f"\n==== 016 VM results: {passed}/{len(ck)} ====")
    sys.exit(0 if not failures else 1)


if __name__ == "__main__":
    main()

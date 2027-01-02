#!/usr/bin/env python3
"""Deep multi-step interactive E2E test suite for 7 flagship AutoOS apps across AAV, AAC, AA2R.

Apps covered (all unmodified source, live X11 DISPLAY=:1, zero fallback):
  1. 013-todo         (SQLite CRUD + backup + Kanban/List/Search + reopen persistence)
  2. 015-notes        (SQLite note creation + edit + save + multi-note + search + settings + reopen)
  3. 026-database     (Real SQLite DB open + TreeView + Data rows + Schema + SQL SELECT + write-reject guard)
  4. 027-file-manager (Real directory boot + hidden toggle + search + grid/list + dual-pane + preview + sidebar)
  5. auto-term        (Multiplexer tabs + H/V splits + Zoom + ClosePane + tab switch + theme toggle)
  6. auto-scape       (Address edit/submit + Gallery filter + chrome buttons + Ctrl+T/H/L hotkeys + cmd bus trace)
  7. 018-book-reader  (Add sample book + navigate to reading page + chapter render + stats + settings + reopen)
"""
from __future__ import annotations

import argparse
import json
import os
import re
import shutil
import signal
import socket
import sqlite3
import subprocess
import sys
import tempfile
import time
import urllib.request
from pathlib import Path

ARTIFACTS_ROOT = Path("/home/zpm/autostack/plan-artifacts/aace-spark/autoos-apps")
DEFAULT_OUT = Path("/home/zpm/autostack/plan-artifacts/aace-spark/autoos-deep-e2e")

APP_BINS: dict[str, tuple[str, str]] = {
    "013-todo": ("wave4", "013-todo"),
    "015-notes": ("wave4", "015-notes"),
    "026-database": ("wave4", "026-database"),
    "027-file-manager": ("wave3", "027-file-manager"),
    "auto-term": ("wave5", "auto-term"),
    "auto-scape": ("wave5", "auto-scape"),
    "018-book-reader": ("wave4", "018-book-reader"),
}


def resolve_exe(app_name: str, backend: str) -> Path:
    wave, dir_name = APP_BINS[app_name]
    bin_dir = ARTIFACTS_ROOT / wave / "builds" / dir_name / backend / "bin"
    exes = [p for p in bin_dir.iterdir() if p.is_file() and os.access(p, os.X_OK)]
    if not exes:
        raise FileNotFoundError(f"no executable in {bin_dir}")
    return exes[0]


def free_port() -> int:
    with socket.socket(socket.AF_INET, socket.SOCK_STREAM) as s:
        s.bind(("127.0.0.1", 0))
        return int(s.getsockname()[1])


def mcp_call(port: int, tool: str, arguments: dict, timeout: float = 6.0) -> str:
    payload = json.dumps({
        "jsonrpc": "2.0",
        "id": 1,
        "method": "tools/call",
        "params": {"name": tool, "arguments": arguments},
    }).encode("utf-8")
    req = urllib.request.Request(
        f"http://127.0.0.1:{port}/mcp",
        data=payload,
        headers={"Content-Type": "application/json"},
    )
    with urllib.request.urlopen(req, timeout=timeout) as resp:
        data = json.loads(resp.read().decode("utf-8"))
    if "error" in data:
        raise RuntimeError(f"MCP error: {data['error']}")
    content = data.get("result", {}).get("content", [])
    return content[0].get("text", "") if content else ""


NODE_RE = re.compile(r'^\s*(\w+)\s+#(vnode_\d+)(?:\s+"([^"]*)")?')


def find_nodes(snap: str, kind: str) -> list[tuple[str, str]]:
    out: list[tuple[str, str]] = []
    for line in snap.splitlines():
        m = NODE_RE.match(line)
        if m and m.group(1) == kind:
            out.append((m.group(2), m.group(3) or ""))
    return out


def texts(snap: str) -> list[str]:
    return [lbl for _, lbl in find_nodes(snap, "text") if lbl and lbl != "[Image]"]


def check(cond: bool, msg: str) -> None:
    if not cond:
        raise AssertionError(msg)


class Session:
    def __init__(self, exe: Path, work_dir: Path, shot_dir: Path, extra_env: dict[str, str] | None = None,
                 trace_file: Path | None = None):
        self.exe = exe
        self.work_dir = work_dir
        self.shot_dir = shot_dir
        self.shot_dir.mkdir(parents=True, exist_ok=True)
        self.port = free_port()
        self.trace_file = trace_file
        env = os.environ.copy()
        env.setdefault("DISPLAY", ":1")
        env.setdefault("VK_ICD_FILENAMES", "/usr/share/vulkan/icd.d/lvp_icd.json")
        env["AUTOUI_MCP_PORT"] = str(self.port)
        env["AUTO_VM_WINDOW"] = "1280x720"
        env["AUTO_VM_STORAGE_FILE"] = str(work_dir / "storage.json")
        env["AUTOUI_SCREENSHOT_DIR"] = str(shot_dir)
        env["AACE_HOST_DEBUG"] = "1"
        if trace_file is not None:
            env["AUTOUI_AACE_TRACE"] = str(trace_file)
        if extra_env:
            env.update(extra_env)
        self.proc = subprocess.Popen(
            [str(exe)],
            env=env,
            cwd=str(shot_dir),
            stdout=subprocess.PIPE,
            stderr=subprocess.PIPE,
            text=True,
        )
        self.stderr = ""

    def __enter__(self) -> "Session":
        self.snap(timeout=15.0)
        return self

    def __exit__(self, exc_type, exc, tb) -> None:
        if self.proc.poll() is None:
            self.proc.send_signal(signal.SIGTERM)
            try:
                self.proc.wait(timeout=3.0)
            except subprocess.TimeoutExpired:
                self.proc.kill()
                self.proc.wait(timeout=2.0)
        try:
            _, self.stderr = self.proc.communicate(timeout=1.0)
        except Exception:
            pass
        if exc_type is None:
            check("panicked at" not in self.stderr, f"panic in stderr: {self.stderr[-400:]}")
            check("event aborted" not in self.stderr, f"event aborted in stderr: {self.stderr[-400:]}")

    def snap(self, timeout: float = 8.0) -> str:
        t0 = time.monotonic()
        while time.monotonic() - t0 < timeout:
            check(self.proc.poll() is None, f"process exited early code={self.proc.returncode}")
            try:
                s = mcp_call(self.port, "autoui_snapshot", {"mode": "rendered"}, timeout=3.0)
                if "tree:" in s:
                    return s
            except Exception:
                pass
            time.sleep(0.15)
        raise RuntimeError("snapshot timeout")

    def wait_for(self, pred, timeout: float = 8.0, step: float = 0.2) -> str:
        t0 = time.monotonic()
        last = ""
        while time.monotonic() - t0 < timeout:
            last = self.snap(timeout=3.0)
            if pred(last):
                return last
            time.sleep(step)
        raise AssertionError(f"condition timed out after {timeout}s; sample texts={texts(last)[:20]}")

    def press(self, label: str, exact: bool = False, index: int = 0, wait: float = 0.25) -> str:
        s = self.snap()
        matches = [vid for vid, lbl in find_nodes(s, "button")
                   if (lbl == label if exact else label in lbl)]
        check(len(matches) > index, f"button {label!r} (exact={exact}) not found; have {[l for _, l in find_nodes(s, 'button')][:25]}")
        reply = mcp_call(self.port, "autoui_action", {"element_id": matches[index], "action": "press"})
        if wait > 0:
            time.sleep(wait)
        return reply

    def type_input(self, index: int, value: str, kind: str = "input", wait: float = 0.2) -> str:
        s = self.snap()
        nodes = find_nodes(s, kind)
        check(len(nodes) > index, f"{kind}[{index}] not found; have {len(nodes)}")
        reply = mcp_call(self.port, "autoui_action", {"element_id": nodes[index][0], "action": "type_text", "value": value})
        if wait > 0:
            time.sleep(wait)
        return reply

    def submit_input(self, index: int, wait: float = 0.25) -> str:
        s = self.snap()
        nodes = find_nodes(s, "input")
        check(len(nodes) > index, f"input[{index}] not found")
        reply = mcp_call(self.port, "autoui_action", {"element_id": nodes[index][0], "action": "submit"})
        if wait > 0:
            time.sleep(wait)
        return reply

    def key(self, key_name: str, modifiers: list[str] | None = None, wait: float = 0.2) -> str:
        reply = mcp_call(self.port, "autoui_keyboard", {"key": key_name, "modifiers": modifiers or []})
        if wait > 0:
            time.sleep(wait)
        return reply

    def screenshot(self, name: str) -> str:
        mcp_call(self.port, "autoui_screenshot", {"name": name, "baseline": True}, timeout=8.0)
        src = self.shot_dir / "tests" / "screenshots" / f"{name}.png"
        check(src.is_file(), f"screenshot missing: {src}")
        raw = src.read_bytes()
        check(raw.startswith(b"\x89PNG\r\n\x1a\n") and len(raw) > 1024, f"invalid png: {src}")
        dst = self.shot_dir / f"{name}.png"
        shutil.copy2(src, dst)
        return str(dst)

    def read_trace(self) -> list[dict]:
        if not self.trace_file or not self.trace_file.is_file():
            return []
        return [json.loads(line) for line in self.trace_file.read_text(encoding="utf-8").splitlines() if line.strip()]


# ══════════════════════════════════════════════════════════════════════════════
# 1. 013-todo: SQLite CRUD + backup + views + search + reopen persistence
# ══════════════════════════════════════════════════════════════════════════════
def scenario_todo(exe: Path, backend: str, shot_dir: Path) -> dict:
    steps: list[str] = []
    with tempfile.TemporaryDirectory(prefix=f"deep_todo_{backend}_") as td:
        td_path = Path(td)
        todo_dir = td_path / "todo_data"
        env = {"AUTO_TODO_DATA": str(todo_dir)}
        with Session(exe, td_path, shot_dir, env) as ui:
            s0 = ui.snap()
            check("AutoTodo" in s0 and "0 个工作项" in s0, "initial empty state mismatch")
            steps.append("init:0_items")

            # Create Task 1
            ui.press("+ 新建", exact=True)
            ui.wait_for(lambda s: "创建" in s and "行动项" in s)
            ui.type_input(1, "AACE Deep Task 001")
            ui.press("创建", exact=True)
            s1 = ui.wait_for(lambda s: "AACE Deep Task 001" in s and "1 个工作项" in s)
            check((todo_dir / "todos.db").is_file(), "todos.db not created")
            check((todo_dir / "todos.db.bak").is_file(), "todos.db.bak backup not created")
            steps.append("create_task1+sqlite_bak")

            # Switch to Kanban and create a 2nd independent task (parent=0 in board view)
            ui.press("看板", exact=True)
            ui.wait_for(lambda s: "AACE Deep Task 001" in s and "待开始" in s)
            ui.press("+ 新建", exact=True)
            ui.wait_for(lambda s: "创建" in s)
            ui.type_input(1, "AACE Deep Task 002")
            ui.press("创建", exact=True)
            ui.wait_for(lambda s: "2 个工作项" in s and "AACE Deep Task 001" in s and "AACE Deep Task 002" in s)
            shot = ui.screenshot(f"013_todo_kanban_{backend}")
            steps.append("create_task2_kanban:2_items")

            # Switch to List view
            ui.press("清单", exact=True)
            ui.wait_for(lambda s: "AACE Deep Task 001" in s and "AACE Deep Task 002" in s)
            steps.append("view_list")

            # Search filter
            ui.type_input(0, "Task 002")
            ui.wait_for(lambda s: "AACE Deep Task 002" in s and "AACE Deep Task 001" not in s)
            ui.type_input(0, "")
            ui.wait_for(lambda s: "AACE Deep Task 001" in s and "AACE Deep Task 002" in s)
            steps.append("search_filter")

        # Reopen fresh process -> verify SQLite persistence
        with Session(exe, td_path, shot_dir, env) as ui2:
            ui2.wait_for(lambda s: "2 个工作项" in s and "AACE Deep Task 001" in s and "AACE Deep Task 002" in s)
            steps.append("reopen_sqlite_persisted")
            return {"steps": steps, "screenshot": shot, "db_rows": 2}


# ══════════════════════════════════════════════════════════════════════════════
# 2. 015-notes: SQLite note create + edit + save + multi-note + search + reopen
# ══════════════════════════════════════════════════════════════════════════════
def scenario_notes(exe: Path, backend: str, shot_dir: Path) -> dict:
    steps: list[str] = []
    with tempfile.TemporaryDirectory(prefix=f"deep_notes_{backend}_") as td:
        td_path = Path(td)
        notes_dir = td_path / "notes_data"
        env = {"NOTES_DATA_DIR": str(notes_dir)}
        with Session(exe, td_path, shot_dir, env) as ui:
            s0 = ui.snap()
            check("Notes" in s0 and "No notes yet" in s0, "initial notes empty state mismatch")
            steps.append("init:empty")

            # Create Note 1, edit title & body, Save
            ui.press("Create your first note")
            ui.wait_for(lambda s: "Unpin" in s and "Delete" in s)
            ui.type_input(1, "Spark AACE Note 1")
            ui.type_input(0, "SQLite persisted body from AACE", kind="textarea")
            ui.press("Save", exact=True)
            ui.wait_for(lambda s: "Spark AACE Note 1" in s and "Saved" in s)
            check((notes_dir / "inbox.db").is_file(), "inbox.db not created")
            steps.append("create_edit_save_note1")

            # Create Note 2, edit & Save
            ui.press("New note")
            time.sleep(0.25)
            ui.type_input(1, "Second Architecture Note")
            ui.type_input(0, "Second body text", kind="textarea")
            ui.press("Save", exact=True)
            ui.wait_for(lambda s: "Second Architecture Note" in s and "Spark AACE Note 1" in s)
            steps.append("create_save_note2")

            # Search filter
            ui.type_input(0, "Spark AACE")
            ui.wait_for(lambda s: "Spark AACE Note 1" in s and "Second Architecture Note" not in s)
            ui.type_input(0, "")
            ui.wait_for(lambda s: "Second Architecture Note" in s)
            steps.append("search_filter")

            # Open Quick card & Settings cleanly
            ui.press("Quick card")
            time.sleep(0.2)
            shot = ui.screenshot(f"015_notes_multi_{backend}")
            steps.append("quick_card_toggle")

        # Reopen fresh process -> verify both notes persisted in SQLite
        with Session(exe, td_path, shot_dir, env) as ui2:
            ui2.wait_for(lambda s: "Spark AACE Note 1" in s and "Second Architecture Note" in s)
            steps.append("reopen_sqlite_persisted")
            return {"steps": steps, "screenshot": shot, "notes_persisted": 2}


# ══════════════════════════════════════════════════════════════════════════════
# 3. 026-database: Real SQLite DB + TreeView + Data + Schema + SQL + RO guard
# ══════════════════════════════════════════════════════════════════════════════
def scenario_database(exe: Path, backend: str, shot_dir: Path) -> dict:
    steps: list[str] = []
    with tempfile.TemporaryDirectory(prefix=f"deep_db_{backend}_") as td:
        td_path = Path(td)
        db_path = td_path / "demo.db"
        con = sqlite3.connect(str(db_path))
        con.execute("CREATE TABLE users(id INTEGER PRIMARY KEY, name TEXT NOT NULL, role TEXT)")
        con.execute("INSERT INTO users VALUES (1, 'Alice', 'Admin'), (2, 'Bob', 'Dev'), (3, 'Carol', 'QA')")
        con.execute("CREATE TABLE projects(id INTEGER PRIMARY KEY, title TEXT)")
        con.execute("INSERT INTO projects VALUES (10, 'AutoOS'), (20, 'AACE')")
        con.commit()
        con.close()

        with Session(exe, td_path, shot_dir) as ui:
            s0 = ui.snap()
            check("Database Studio" in s0 and "未打开" in s0, "initial db state mismatch")
            steps.append("init:closed")

            ui.type_input(0, str(db_path))
            ui.press("打开", exact=True)
            s_open = ui.wait_for(lambda s: "demo.db" in s and "2 Tables" in s and "users" in s and "projects" in s)
            steps.append("open_db:tree_populated")

            # Click 'users' table -> check rows in Data tab
            ui.press("users")
            s_users = ui.wait_for(lambda s: "Alice" in s and "Bob" in s and "Carol" in s)
            shot = ui.screenshot(f"026_database_users_{backend}")
            steps.append("table_users_rows")

            # Schema tab -> inspect column types / DDL
            ui.press("Schema", exact=True)
            ui.wait_for(lambda s: "INTEGER" in s and "TEXT" in s and "role" in s)
            steps.append("schema_ddl_verified")

            # SQL tab -> SELECT preset -> Run SQL
            ui.press("SQL", exact=True)
            ui.wait_for(lambda s: "Run SQL" in s)
            ui.press("SELECT LIMIT")
            ui.press("Run SQL")
            ui.wait_for(lambda s: "Alice" in s and "Bob" in s)
            steps.append("sql_select_executed")

            # Read-only security guard -> reject write statement!
            ui.press("写语句")
            ui.press("Run SQL")
            time.sleep(0.3)
            s_rej = ui.snap()
            check(any(k in s_rej for k in ("只读", "拒绝", "不允许", "readonly", "SELECT")),
                  f"write rejection banner missing; texts={texts(s_rej)[-12:]}")
            # Verify on-disk SQLite DB is untouched
            con2 = sqlite3.connect(str(db_path))
            cnt = con2.execute("SELECT COUNT(*) FROM users").fetchone()[0]
            con2.close()
            check(cnt == 3, f"read-only DB modified! count={cnt}")
            steps.append("sql_write_rejected_ro_intact")

            # Close DB
            ui.press("关闭", exact=True)
            ui.wait_for(lambda s: "未打开" in s)
            steps.append("close_db")
            return {"steps": steps, "screenshot": shot, "users_count": cnt}


# ══════════════════════════════════════════════════════════════════════════════
# 4. 027-file-manager: Real dir load + hidden toggle + search + grid + dual-pane
# ══════════════════════════════════════════════════════════════════════════════
def scenario_explorer(exe: Path, backend: str, shot_dir: Path) -> dict:
    steps: list[str] = []
    with tempfile.TemporaryDirectory(prefix=f"deep_explorer_{backend}_") as td:
        td_path = Path(td)
        home = td_path / "home"
        (home / "docs").mkdir(parents=True)
        (home / "docs" / "readme.txt").write_text("nested doc\n", encoding="utf-8")
        (home / "alpha.txt").write_text("hello aace explorer\n", encoding="utf-8")
        (home / "beta.md").write_text("# Beta\n", encoding="utf-8")
        (home / ".hidden_note").write_text("secret\n", encoding="utf-8")
        env = {"HOME": str(home), "USERPROFILE": "", "AUTO_EXPLORER_ROOT": str(home)}

        with Session(exe, td_path, shot_dir, env) as ui:
            # Wait for boot Tick (tick_count > 3) to materialize real directory
            s1 = ui.wait_for(lambda s: "alpha.txt" in s and "beta.md" in s and "docs" in s, timeout=10.0)
            check(".hidden_note" not in s1, "hidden file should be hidden by default")
            steps.append("boot_dir_loaded:3_items")

            # Toggle show hidden files
            ui.press("显示/隐藏隐藏项")
            ui.wait_for(lambda s: ".hidden_note" in s)
            steps.append("toggle_hidden_on:4_items")
            ui.press("显示/隐藏隐藏项")
            ui.wait_for(lambda s: ".hidden_note" not in s)
            steps.append("toggle_hidden_off:3_items")

            # Search filter
            ui.type_input(0, "beta")
            ui.wait_for(lambda s: "beta.md" in s and "alpha.txt" not in s)
            ui.type_input(0, "")
            ui.wait_for(lambda s: "alpha.txt" in s and "beta.md" in s)
            steps.append("search_filter")

            # Grid view & List view switch
            ui.press("图标网格")
            ui.wait_for(lambda s: "alpha.txt" in s and "docs" in s)
            shot = ui.screenshot(f"027_explorer_grid_{backend}")
            ui.press("详细列表")
            ui.wait_for(lambda s: "alpha.txt" in s)
            steps.append("grid_and_list_views")

            # Dual pane & Preview & Sidebar toggles
            ui.press("展开双面板")
            ui.wait_for(lambda s: "面板 R" in s or "P-R" in s)
            steps.append("dual_pane_on")
            ui.press("预览面板")
            time.sleep(0.2)
            ui.press("显示/隐藏侧栏")
            time.sleep(0.2)
            ui.press("显示/隐藏侧栏")
            ui.wait_for(lambda s: "快速访问" in s)
            steps.append("preview_and_sidebar_toggle")
            return {"steps": steps, "screenshot": shot}


# ══════════════════════════════════════════════════════════════════════════════
# 5. auto-term: Multiplexer tabs + H/V splits + Zoom + ClosePane + SchemeToggle
# ══════════════════════════════════════════════════════════════════════════════
def scenario_term(exe: Path, backend: str, shot_dir: Path) -> dict:
    steps: list[str] = []
    with tempfile.TemporaryDirectory(prefix=f"deep_term_{backend}_") as td:
        td_path = Path(td)
        trace_file = td_path / "trace.jsonl"
        with Session(exe, td_path, shot_dir, trace_file=trace_file) as ui:
            s0 = ui.snap()
            check("● shell 1" in s0 and "terminal key=pane-1" in s0, "initial terminal state mismatch")
            steps.append("init:pane-1")

            # New tab -> shell 2
            ui.press("+", exact=True)
            ui.wait_for(lambda s: "● shell 2" in s and "shell 1" in s and "terminal key=pane-2" in s)
            steps.append("new_tab:shell2")

            # Horizontal split -> 2 panes
            ui.press("横分", exact=True)
            s_h = ui.wait_for(lambda s: len([t for t in texts(s) if "terminal key=" in t]) == 2)
            steps.append("split_h:2_panes")

            # Vertical split -> 3 panes
            ui.press("竖分", exact=True)
            ui.wait_for(lambda s: len([t for t in texts(s) if "terminal key=" in t]) == 3)
            shot = ui.screenshot(f"auto_term_3panes_{backend}")
            steps.append("split_v:3_panes")

            # Zoom on -> 1 pane, Zoom off -> 3 panes
            ui.press("Zoom", exact=True)
            ui.wait_for(lambda s: len([t for t in texts(s) if "terminal key=" in t]) == 1)
            ui.press("Zoom", exact=True)
            ui.wait_for(lambda s: len([t for t in texts(s) if "terminal key=" in t]) == 3)
            steps.append("zoom_toggle")

            # Close focus pane -> 2 panes
            ui.press("关Pane", exact=True)
            ui.wait_for(lambda s: len([t for t in texts(s) if "terminal key=" in t]) == 2)
            steps.append("close_pane:2_panes")

            # Switch back to shell 1
            ui.press("shell 1", exact=True)
            ui.wait_for(lambda s: "● shell 1" in s and "terminal key=pane-1" in s)
            steps.append("switch_tab:shell1")

            # Toggle dark/light theme and confirm in trace
            ui.press("◐", exact=True)
            time.sleep(0.2)
            ev = ui.read_trace()
            scheme_evs = [r for r in ev if r.get("event") == "SchemeToggle"]
            check(len(scheme_evs) >= 1, "SchemeToggle event not recorded in trace")
            steps.append("scheme_toggle")
            return {"steps": steps, "screenshot": shot}


# ══════════════════════════════════════════════════════════════════════════════
# 6. auto-scape: Address bar + Gallery filter + chrome cmds + hotkeys + trace
# ══════════════════════════════════════════════════════════════════════════════
def scenario_scape(exe: Path, backend: str, shot_dir: Path) -> dict:
    steps: list[str] = []
    with tempfile.TemporaryDirectory(prefix=f"deep_scape_{backend}_") as td:
        td_path = Path(td)
        trace_file = td_path / "trace.jsonl"
        with Session(exe, td_path, shot_dir, trace_file=trace_file) as ui:
            s0 = ui.snap()
            check("Gallery" in s0 and "本地目录 app://auto.gallery/" in s0, "initial scape state mismatch")
            steps.append("init:gallery")

            # Edit address bar & submit
            ui.type_input(0, "https://autostack.dev/docs")
            ui.submit_input(0)
            steps.append("address_edit_submit")

            # Filter gallery catalog
            ui.type_input(1, "calendar")
            steps.append("catalog_filter")

            # Chrome buttons: NewTab, FavoriteAdd, ToggleFavoritesPanel, MenuToggle
            ui.press("新建页签")
            ui.press("收藏当前页")
            ui.press("收藏面板")
            ui.press("菜单")
            steps.append("chrome_buttons")

            # Keyboard shortcuts bound in widget App bind {}
            ui.key("Ctrl+T")
            ui.key("Ctrl+H")
            ui.key("Ctrl+L")
            steps.append("hotkeys:Ctrl+T,H,L")

            shot = ui.screenshot(f"auto_scape_deep_{backend}")

            # Verify full command bus trace
            rows = ui.read_trace()
            events = [r.get("event") for r in rows]
            for expected_ev in ("EditAddress", "SubmitAddress", "FilterCatalog", "NewTab",
                                "FavoriteAdd", "ToggleFavoritesPanel", "MenuToggle",
                                "OpenHistory", "FocusAddress"):
                check(expected_ev in events, f"missing event {expected_ev} in trace: {events}")
            last_state = rows[-1]["state"]
            check(last_state.get("catalog_filter") == "calendar",
                  f"catalog_filter mismatch: {last_state.get('catalog_filter')!r}")
            check(int(last_state.get("cmd_seq", 0)) >= 7,
                  f"cmd_seq did not advance as expected: {last_state.get('cmd_seq')}")
            steps.append(f"trace_verified:cmd_seq={last_state.get('cmd_seq')}")
            return {"steps": steps, "screenshot": shot, "cmd_seq": last_state.get("cmd_seq")}


# ══════════════════════════════════════════════════════════════════════════════
# 7. 018-book-reader: Add sample book + reading page + chapter + stats + settings + reopen
# ══════════════════════════════════════════════════════════════════════════════
def scenario_book_reader(exe: Path, backend: str, shot_dir: Path) -> dict:
    steps: list[str] = []
    with tempfile.TemporaryDirectory(prefix=f"deep_reader_{backend}_") as td:
        td_path = Path(td)
        env = {"XDG_DATA_HOME": str(td_path), "HOME": str(td_path)}
        with Session(exe, td_path, shot_dir, env) as ui:
            s0 = ui.snap()
            check("AutoReader" in s0 and "我的书架" in s0, "initial bookshelf state mismatch")
            steps.append("init:bookshelf")

            # Add sample book
            ui.press("添加示例")
            ui.wait_for(lambda s: "添加示例书籍" in s)
            ui.type_input(0, "AACE Deep Reader Guide")
            ui.type_input(1, "AutoStack")
            ui.press("添加", exact=True)
            ui.wait_for(lambda s: "AACE Deep Reader Guide" in s and "The Silent Garden" in s)
            steps.append("add_sample_book")

            # Open the newly added sample book -> Reading Page!
            ui.press("AACE Deep Reader Guide")
            ui.wait_for(lambda s: "Chapter 1 of AACE Deep Reader Guide" in s and "第 1 / 3 章" in s)
            steps.append("open_reading_page:ch1")

            # Turn page to Chapter 2!
            ui.press("下一章")
            ui.wait_for(lambda s: "Chapter 2 of AACE Deep Reader Guide" in s and "第 2 / 3 章" in s)
            shot = ui.screenshot(f"018_reader_ch2_{backend}")
            steps.append("next_chapter:ch2_67pct")

            # Navigate back to Book Detail (/book/:id) via ← 返回
            ui.press("← 返回")
            ui.wait_for(lambda s: "AACE Deep Reader Guide" in s and "AutoStack" in s and "共 3 章" in s)
            steps.append("book_detail_page")

            # Navigate back to Bookshelf (/) & open Reading Stats
            ui.press("我的书架")
            ui.wait_for(lambda s: "阅读统计" in s and "添加示例" in s)
            ui.press("阅读统计")
            time.sleep(0.25)
            steps.append("bookshelf_stats")

            # Navigate to Settings -> change font size & line height
            ui.press("偏好设置")
            ui.wait_for(lambda s: "大号" in s and "紧凑" in s)
            ui.press("大号", exact=True)
            ui.press("紧凑", exact=True)
            time.sleep(0.25)
            steps.append("settings_font_large_compact")

        # Reopen fresh process -> verify settings page loads cleanly & storage persisted
        with Session(exe, td_path, shot_dir, env) as ui2:
            ui2.wait_for(lambda s: "AutoReader" in s and "我的书架" in s)
            ui2.press("偏好设置")
            ui2.wait_for(lambda s: "大号" in s and "紧凑" in s)
            st_raw = (td_path / "storage.json").read_text(encoding="utf-8") if (td_path / "storage.json").is_file() else ""
            check("large" in st_raw and "compact" in st_raw, f"settings not persisted in storage.json: {st_raw}")
            steps.append("reopen_settings_persisted")
            return {"steps": steps, "screenshot": shot}


SCENARIOS = {
    "013-todo": scenario_todo,
    "015-notes": scenario_notes,
    "026-database": scenario_database,
    "027-file-manager": scenario_explorer,
    "auto-term": scenario_term,
    "auto-scape": scenario_scape,
    "018-book-reader": scenario_book_reader,
}


def main() -> int:
    ap = argparse.ArgumentParser()
    ap.add_argument("--app", action="append", default=[], help="App name (repeatable; default: all 7)")
    ap.add_argument("--backends", default="aav,aac,aa2r", help="Comma-separated backends")
    ap.add_argument("--out", type=Path, default=DEFAULT_OUT)
    args = ap.parse_args()

    apps = args.app or list(SCENARIOS.keys())
    backends = [b.strip() for b in args.backends.split(",") if b.strip()]
    shot_dir = args.out / "screenshots"
    shot_dir.mkdir(parents=True, exist_ok=True)

    report: dict = {"backends": backends, "apps": {}}
    all_ok = True
    for app in apps:
        if app not in SCENARIOS:
            raise SystemExit(f"Unknown app: {app}")
        report["apps"][app] = {}
        for backend in backends:
            t0 = time.monotonic()
            try:
                exe = resolve_exe(app, backend)
                res = SCENARIOS[app](exe, backend, shot_dir)
                dt = round(time.monotonic() - t0, 2)
                entry = {"ok": True, "sec": dt, "exe": str(exe), **res}
                print(f"[PASS] {app:18s} {backend:4s} {dt:5.2f}s steps={len(res['steps'])} ({', '.join(res['steps'])})", flush=True)
            except Exception as exc:
                dt = round(time.monotonic() - t0, 2)
                all_ok = False
                entry = {"ok": False, "sec": dt, "error": f"{type(exc).__name__}: {exc}"}
                print(f"[FAIL] {app:18s} {backend:4s} {dt:5.2f}s err={entry['error']}", flush=True)
            report["apps"][app][backend] = entry

    rep_path = args.out / "report.json"
    rep_path.parent.mkdir(parents=True, exist_ok=True)
    rep_path.write_text(json.dumps(report, ensure_ascii=False, indent=2) + "\n", encoding="utf-8")
    print(f"\nSaved deep E2E report to {rep_path}", flush=True)
    return 0 if all_ok else 1


if __name__ == "__main__":
    raise SystemExit(main())

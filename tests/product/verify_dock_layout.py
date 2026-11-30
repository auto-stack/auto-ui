"""Exercise the packaged workbench through the native VM or generated Vue."""

import argparse
from concurrent.futures import ThreadPoolExecutor
import ctypes
import functools
import hashlib
import http.client
import http.server
import json
import os
from pathlib import Path
import re
import shutil
import subprocess
import sys
import tempfile
import threading
import time

from verify_file_dialog import Session, free_port, owned_tree, sha, windows_for


REPO = Path(__file__).resolve().parents[2]
WORKBENCH = "examples/dock-workbench"
ISOLATION = "tests/product/fixtures/dock-layout"
DOCK_PACKAGE = "packages/dock-layout"
EDITOR = "examples/ui/041-auto-edit"
EDITOR_INPUTS = (EDITOR, "examples/ui/stylekit", DOCK_PACKAGE, "packages/themes",
                 "packages/tree-view", "packages/file-dialog", "packages/pagination")
BLUEPRINTS = "packages/blueprints"
STORAGE_KEY = "dock-workbench.primary.v1"
CASE_BUDGET_SECONDS = 10
EDITOR_CASE_WINDOW = (800, 520)


def editor_case(args):
    return args.case in ("editor", "editor-reopen", "editor-invalid-layout")


def case_app(args):
    return EDITOR if editor_case(args) else ISOLATION if args.case == "isolation" else WORKBENCH


def input_trees(args):
    if editor_case(args):
        return ((REPO, "auto-ui", EDITOR_INPUTS), (REPO.parent / "auto-lang", "auto-lang", (BLUEPRINTS,)))
    return ((REPO, "", (case_app(args), DOCK_PACKAGE)),)


def source_hashes(args, prepared=False):
    return {
        (Path(group) / file.relative_to(tree)).as_posix(): sha(file)
        for root, group, paths in input_trees(args)
        for tree in (args.out_dir / "source" / group if prepared else root,)
        for path in paths
        for file in sorted((tree / path).rglob("*.at"))
        if not any(part in {".am", ".auto", "gen", "node_modules"} for part in file.relative_to(tree / path).parts)
    }


def tool_sha(path):
    digest = hashlib.sha256()
    with path.open("rb") as stream:
        for block in iter(lambda: stream.read(1024 * 1024), b""):
            digest.update(block)
    return digest.hexdigest()


def vue_project(args):
    return args.out_dir / "source" / case_app(args) / "gen/front/vue"


def fingerprints(args):
    source = source_hashes(args)
    if source_hashes(args, prepared=True) != source:
        raise RuntimeError("Preparation is stale: relocated app or package sources differ")
    bundle = {}
    if args.backend == "vue":
        dist = vue_project(args) / "dist"
        if not (dist / "index.html").is_file():
            raise RuntimeError("Preparation is stale: generated Vue index is missing")
        bundle = {file.relative_to(dist).as_posix(): sha(file) for file in sorted(dist.rglob("*")) if file.is_file()}
    paths = (args.auto_bin, args.ui_tool_bin)
    with ThreadPoolExecutor(max_workers=2) as workers:
        tools = {name: {"path": str(path), "build_directory": path.parent.name, "sha256": digest}
                 for name, path, digest in zip(("auto", "ui"), paths, workers.map(tool_sha, paths))}
    return {
        "backend": args.backend,
        "app": case_app(args),
        "launch": "vite development bundle / Chromium" if args.backend == "vue" else "auto run -r vm",
        "tools": tools,
        "source": source,
        "vue_bundle": bundle,
    }


def prepare(args):
    for root, group, paths in input_trees(args):
        for path in paths:
            shutil.copytree(root / path, args.out_dir / "source" / group / path, dirs_exist_ok=True,
                            ignore=shutil.ignore_patterns("gen", "node_modules", "__pycache__", ".auto", ".am"))
    if args.backend == "vue":
        env = dict(os.environ, AUTO_UI_TOOL_BIN=str(args.ui_tool_bin))
        app = args.out_dir / "source" / case_app(args)
        generated = vue_project(args)
        pnpm = shutil.which("pnpm")
        if not pnpm:
            raise RuntimeError("Vue preparation requires pnpm")
        with (args.out_dir / "prepare-vue.log").open("wb") as log:
            def run(argv, cwd):
                subprocess.run(argv, cwd=cwd, env=env, check=True, stdout=log, stderr=subprocess.STDOUT)
            run([args.auto_bin, "gen", "-p"], app)
            run([pnpm, "install", "--prefer-offline"], generated)
            run([pnpm, "exec", "vite", "build", "--mode", "development", "--minify", "false"], generated)
    (args.out_dir / "prepared.json").write_text(json.dumps(fingerprints(args)), encoding="utf-8")


class NativeWorkbench(Session):
    def __init__(self, args, case_dir, index, app=WORKBENCH):
        self.port = free_port()
        self.trace = []
        self.out = case_dir
        self.index = index
        self.storage = case_dir / "storage.json"
        self.log = (case_dir / f"session-{index}.log").open("wb")
        env = dict(os.environ, AUTOUI_MCP_PORT=str(self.port), AUTO_UI_TOOL_BIN=str(args.ui_tool_bin),
                   AUTO_VM_STORAGE_FILE=str(self.storage))
        env.pop("AUTO_OPEN_PATH", None)
        if os.name != "nt":
            env.pop("WAYLAND_DISPLAY", None)
        self.command = [str(args.auto_bin), "run", "-r", "vm"]
        app_path = Path("auto-ui") / EDITOR if app == EDITOR else Path(app)
        self.process = subprocess.Popen(
            self.command, cwd=args.out_dir / "source" / app_path, env=env, stdout=self.log,
            stderr=subprocess.STDOUT,
            creationflags=subprocess.CREATE_NO_WINDOW if os.name == "nt" else 0,
        )
        self.owned = {self.process.pid}
        try:
            if app == ISOLATION:
                self.wait(lambda tree: "笔记甲计数" in tree and "笔记乙计数" in tree, timeout=6)
            elif app == EDITOR:
                # Xvfb has no window manager to focus a new desktop app.
                if args.case == "editor":
                    self.focus_editor_window()
                self.wait(lambda tree: "移动 编辑" in tree and "EXPLORER" in tree, timeout=6)
            else:
                self.wait(lambda tree: "停靠工作台" in tree and "工作台笔记" in tree, timeout=6)
            self.owned |= set(owned_tree(self.process.pid))
            self.windows = windows_for(self.owned)
            assert self.windows, "No native window belongs to the VM session"
        except Exception:
            self.cleanup_failure()
            raise

    def focus_editor_window(self):
        until = time.monotonic() + 5
        while time.monotonic() <= until:
            self.owned |= set(owned_tree(self.process.pid))
            windows = windows_for(self.owned)
            if windows:
                handle = windows[0]["handle"]
                info = x11_window_info(handle)
                if "Map State: IsViewable" in info:
                    with X11Input(handle, info) as pointer:
                        pointer.resize(*EDITOR_CASE_WINDOW)
                        return
            time.sleep(.07)
        raise AssertionError("The editor did not create its own X11 window")

    def press(self, label):
        if label != "退出夹具":
            return super().press(label)
        quit_node = self.node("退出工作台")
        request = json.dumps({"jsonrpc": "2.0", "id": "quit", "method": "tools/call", "params": {
            "name": "autoui_action", "arguments": {"element_id": quit_node, "action": "press"},
        }})
        connection = http.client.HTTPConnection("127.0.0.1", self.port, timeout=.8)
        try:
            connection.request("POST", "/mcp", request, {"Content-Type": "application/json"})
            response = json.load(connection.getresponse())
            assert "error" not in response and not response.get("result", {}).get("isError"), response
        except (TimeoutError, ConnectionError):
            # A successful VM exit can close the socket before the reply is flushed.
            self.trace.append({"quit": "no reply before the quit request timeout"})
        finally:
            connection.close()
        try:
            result = self.process.wait(timeout=1.1)
        except subprocess.TimeoutExpired:
            if os.name != "nt":
                raise
            handle = ctypes.c_void_p(self.windows[0]["handle"])
            assert ctypes.windll.user32.PostMessageW(handle, 0x0010, 0, 0), "Window close request failed"
            self.trace.append({"quit": "ordinary window close after the button request remained pending"})
            result = self.process.wait(timeout=2)
        assert result == 0, "The workbench did not exit normally"

    def bounds_snap(self):
        return self.call("autoui_snapshot", include_styles=False, include_bounds=True)


def x11_window_info(window):
    return subprocess.check_output(["xwininfo", "-id", window], encoding="utf-8",
                                   env=dict(os.environ, LC_ALL="C"), timeout=1.5)


class X11Input:
    """Deliver actual window events on the product case's private Xvfb display."""

    def __init__(self, window, info=None):
        from ctypes import c_char_p, c_int, c_uint, c_ulong, c_void_p

        self.x11 = ctypes.CDLL("libX11.so.6")
        self.xt = ctypes.CDLL("libXtst.so.6")
        self.x11.XOpenDisplay.argtypes = [c_char_p]
        self.x11.XOpenDisplay.restype = c_void_p
        self.x11.XSetInputFocus.argtypes = [c_void_p, c_ulong, c_int, c_ulong]
        self.x11.XResizeWindow.argtypes = [c_void_p, c_ulong, c_uint, c_uint]
        self.x11.XStringToKeysym.argtypes = [c_char_p]
        self.x11.XStringToKeysym.restype = c_ulong
        self.x11.XKeysymToKeycode.argtypes = [c_void_p, c_ulong]
        self.x11.XSync.argtypes = [c_void_p, c_int]
        self.x11.XCloseDisplay.argtypes = [c_void_p]
        self.xt.XTestFakeMotionEvent.argtypes = [c_void_p, c_int, c_int, c_int, c_ulong]
        self.xt.XTestFakeButtonEvent.argtypes = [c_void_p, c_uint, c_int, c_ulong]
        self.xt.XTestFakeKeyEvent.argtypes = [c_void_p, c_uint, c_int, c_ulong]

        info = info or x11_window_info(window)
        assert "Map State: IsViewable" in info, info
        coordinates = dict(re.findall(r"Absolute upper-left ([XY]):\s*(-?\d+)", info))
        self.x, self.y = int(coordinates["X"]), int(coordinates["Y"])
        self.display = self.x11.XOpenDisplay(None)
        assert self.display, "An X11 display is required"
        self.window = int(window, 16)
        self.x11.XSetInputFocus(self.display, self.window, 2, 0)
        self.x11.XSync(self.display, 0)

    def __enter__(self):
        return self

    def __exit__(self, *_):
        self.x11.XCloseDisplay(self.display)

    def move(self, x, y):
        assert self.xt.XTestFakeMotionEvent(self.display, 0, self.x + x, self.y + y, 0)
        self.x11.XSync(self.display, 0)

    def resize(self, width, height):
        self.x11.XResizeWindow(self.display, self.window, width, height)
        self.x11.XSync(self.display, 0)

    def button(self, pressed):
        assert self.xt.XTestFakeButtonEvent(self.display, 1, int(pressed), 0)
        self.x11.XSync(self.display, 0)

    def key(self, name):
        symbol = self.x11.XStringToKeysym(name.encode())
        keycode = self.x11.XKeysymToKeycode(self.display, symbol)
        assert keycode, name
        for pressed in (True, False):
            assert self.xt.XTestFakeKeyEvent(self.display, keycode, int(pressed), 0)
        self.x11.XSync(self.display, 0)

def stored_console(document):
    assert document["version"] == 1 and "console" not in document["hidden"], document
    group = next(node for node in document["nodes"] if node.get("active") == "console")
    assert "console" in group["panels"], group


def capture_native(session, path):
    if os.name == "nt":
        from verify_media_player import Native

        Native.capture(session).save(path)
    else:
        subprocess.run(["import", "-window", session.windows[0]["handle"], path], check=True, timeout=2)


def read_layout(session):
    return json.loads(json.loads(session.storage.read_text(encoding="utf-8"))[STORAGE_KEY])


def native_workbench(args, case_dir):
    session = NativeWorkbench(args, case_dir, 1)
    try:
        first = session.snapshot()
        assert "工作区文件" in first and "工作区已就绪" not in first
        old_resize = session.node("缩小分割 1")
        session.press("面板")
        session.wait(lambda tree: "恢复 控制台" in tree, timeout=3)
        session.press("恢复 控制台")
        session.wait(lambda tree: "工作区已就绪" in tree and "工作台笔记" in tree, timeout=3)
        new_resize = session.node("缩小分割 1")
        assert new_resize != old_resize
        stale, message = session.call("autoui_action", allow_error=True, element_id=old_resize, action="press")
        assert stale and "VNode not found" in message, message
        session.call("autoui_action", element_id=new_resize, action="press")
        until = time.monotonic() + 1.5
        while time.monotonic() <= until:
            layout = read_layout(session)
            weights = next(node["weights"] for node in layout["nodes"] if node["id"] == layout["root"])
            if weights != [1600, 6200, 2200]:
                break
            time.sleep(.03)
        assert weights[0] < 1600 and sum(weights) == 10000, weights
        stored_console(layout)
        snapshot = session.bounds_snap()
        (case_dir / "layout.txt").write_text(snapshot, encoding="utf-8")
        if os.name != "nt":
            capture_native(session, case_dir / "restored.png")
        session.close()
    except Exception:
        if not session.log.closed:
            session.cleanup_failure()
        raise
    return {"window": session.windows, "layout": layout, "closed_port": session.port, "stale_resize_rejected": True,
            "storage_path": str(session.storage)}


def native_reopen(args, case_dir):
    shutil.copy2(args.resume_storage, case_dir / "storage.json")
    session = NativeWorkbench(args, case_dir, 1)
    try:
        session.wait(lambda tree: "工作区已就绪" in tree and "工作台笔记" in tree, timeout=3)
        snapshot = session.bounds_snap()
        (case_dir / "reopened.txt").write_text(snapshot, encoding="utf-8")
        session.close()
    except Exception:
        if not session.log.closed:
            session.cleanup_failure()
        raise
    return {"source_storage": str(args.resume_storage), "window": session.windows, "closed_port": session.port}


def native_invalid_layout(args, case_dir):
    invalid_cases = {
        "bad-version": ({"version": 2, "root": None, "nodes": [], "hidden": []}, "unsupported_layout_version"),
        "unknown-panel": ({"version": 1, "root": "tabs", "nodes": [
            {"id": "tabs", "kind": "tabs", "panels": ["unregistered"], "active": "unregistered"},
        ], "hidden": []}, "unknown_panel"),
        "bad-weights": ({"version": 1, "root": "split", "nodes": [
            {"id": "split", "kind": "split", "axis": "horizontal", "children": ["left", "right"], "weights": [1, 1]},
            {"id": "left", "kind": "tabs", "panels": ["assets"], "active": "assets"},
            {"id": "right", "kind": "tabs", "panels": ["notes"], "active": "notes"},
        ], "hidden": ["console", "details", "preview"]}, "invalid_size"),
        "duplicate-id": ({"version": 1, "root": "same", "nodes": [
            {"id": "same", "kind": "tabs", "panels": ["notes"], "active": "notes"},
            {"id": "same", "kind": "tabs", "panels": ["assets"], "active": "assets"},
        ], "hidden": ["console", "details", "preview"]}, "invalid_layout"),
    }
    document, error = invalid_cases[args.case]
    invalid = json.dumps(document)
    storage_file = case_dir / "storage.json"
    storage_file.write_text(json.dumps({STORAGE_KEY: invalid}), encoding="utf-8")
    session = NativeWorkbench(args, case_dir, 1)
    try:
        session.wait(lambda tree: error in tree and "工作区文件" in tree)
        assert json.loads(storage_file.read_text(encoding="utf-8"))[STORAGE_KEY] == invalid
        session.press("重置布局")
        session.wait(lambda tree: "工作区文件" in tree and error not in tree)
        stored = json.loads(json.loads(storage_file.read_text(encoding="utf-8"))[STORAGE_KEY])
        assert stored["version"] == 1 and stored["hidden"] == ["console"], stored
        session.close()
    except Exception:
        if not session.log.closed:
            session.cleanup_failure()
        raise
    return {"rejected": error, "restored_from_default": stored, "closed_port": session.port}


def native_isolation(args, case_dir):
    session = NativeWorkbench(args, case_dir, 1, ISOLATION)
    try:
        session.press("笔记甲计数")
        session.wait(lambda tree: "笔记甲计数 1" in tree and "笔记乙计数 0" in tree)
        session.press("隐藏 便笺甲")
        hidden = session.wait(lambda tree: "甲修订 1" in tree and "编辑甲内容" in tree and "笔记甲计数" not in tree)
        assert "乙修订 0" in hidden and "笔记乙计数 0" in hidden

        panel_menus = re.findall(r'button #(vnode_\d+) "面板"', hidden)
        assert len(panel_menus) == 2, panel_menus
        session.call("autoui_action", element_id=panel_menus[0], action="press")
        session.wait(lambda tree: "恢复 便笺甲" in tree)
        session.press("恢复 便笺甲")
        session.wait(lambda tree: "甲修订 2" in tree and "笔记甲计数 1" in tree and "笔记乙计数 0" in tree)

        session.press("循环布局")
        invalid = session.wait(lambda tree: "invalid_layout" in tree)
        assert "甲修订 2" in invalid and "笔记甲计数 1" in invalid and "笔记乙计数 0" in invalid
        session.press("未提供的插槽")
        missing = session.wait(lambda tree: "invalid_slot" in tree)
        assert "甲修订 2" in missing and "乙修订 0" in missing
        assert "笔记甲计数 1" in missing and "笔记乙计数 0" in missing
        session.close()
    except Exception:
        if not session.log.closed:
            session.cleanup_failure()
        raise
    return {"same_ids_isolated": True, "local_state_retained": True, "rejected": ["invalid_layout", "invalid_slot"],
            "closed_port": session.port}


def visible_dividers(image_path):
    from PIL import Image

    with Image.open(image_path) as image:
        rgb = image.convert("RGB")
        y = rgb.height // 2
        pane = rgb.getpixel((rgb.width // 2, y))
        edges = [x for x in range(100, rgb.width - 100) if rgb.getpixel((x, y)) != pane]
        return [x for x in edges if x - 1 not in edges and all(x + i in edges for i in range(7))]


def wait_dividers(session, path, predicate, timeout=2):
    until = time.monotonic() + timeout
    while time.monotonic() <= until:
        capture_native(session, path)
        edges = visible_dividers(path)
        if predicate(edges):
            return edges
        time.sleep(.05)
    raise AssertionError(f"Unexpected painted splitter edges: {edges}")


def native_drag(args, case_dir):
    session = NativeWorkbench(args, case_dir, 1)
    try:
        before = case_dir / "before.png"
        baseline = session.storage.read_text(encoding="utf-8")
        dividers = wait_dividers(session, before, lambda edges: len(edges) == 2)
        first, second = dividers
        with X11Input(session.windows[0]["handle"]) as pointer:
            if args.case == "resize":
                point, destination = (first + 4, 350), (first + 40, 350)
            else:
                point, destination = (first + 18, 87), (second + 32, 165)
            pointer.move(*point)
            pointer.button(True)
            session.wait(lambda tree: "取消拖动" in tree, timeout=1.5)
            pointer.move(*destination)
            pointer.key("Escape")
            session.wait(lambda tree: "取消拖动" not in tree, timeout=1.5)
            pointer.button(False)
            assert session.storage.read_text(encoding="utf-8") == baseline

            pointer.move(*point)
            pointer.button(True)
            session.wait(lambda tree: "取消拖动" in tree, timeout=1.5)
            pointer.move(*destination)
            pointer.button(False)
            session.wait(lambda tree: "取消拖动" not in tree, timeout=1.5)

        deadline = time.monotonic() + 1.5
        while time.monotonic() <= deadline:
            current = json.loads(session.storage.read_text(encoding="utf-8"))
            if STORAGE_KEY in current:
                break
            time.sleep(.03)
        layout = json.loads(current[STORAGE_KEY])
        after = case_dir / "after.png"
        if args.case == "resize":
            weights = next(node["weights"] for node in layout["nodes"] if node["id"] == layout["root"])
            assert sum(weights) == 10000 and weights[0] > 1600, weights
            wait_dividers(session, after, lambda edges: edges and abs(edges[0] - first - 36) <= 1)
        else:
            moved_group = next(node for node in layout["nodes"] if node.get("active") == "notes")
            assert any(node.get("children") == [moved_group["id"], "properties"] for node in layout["nodes"])
            session.wait(lambda tree: "工作台笔记" in tree and "预览" in tree, timeout=1.5)
            wait_dividers(session, after, lambda edges: len(edges) == 3)
        session.close()
    except Exception:
        if not session.log.closed:
            session.cleanup_failure()
        raise
    return {"pointer_cancelled_without_write": True, "dividers_before": dividers,
            "dividers_after": visible_dividers(after), "layout": layout, "closed_port": session.port}


class NativeEditor(NativeWorkbench):
    def __init__(self, args, case_dir):
        super().__init__(args, case_dir, 1, EDITOR)

    def press(self, label):
        if label != "退出夹具":
            return Session.press(self, label)
        dirty = '"*"' in self.snapshot()
        self.call("autoui_keyboard", key="Alt+F4")
        if dirty:
            self.wait(lambda tree: "不保存退出" in tree, timeout=1.5)
            Session.press(self, "不保存退出")

    def wait_state(self, predicate, timeout=2):
        until = time.monotonic() + timeout
        while time.monotonic() <= until:
            state = self.call("autoui_state")
            if predicate(state):
                return state
            time.sleep(.04)
        raise AssertionError(state)

    def stored_layout(self):
        contents = json.loads(self.storage.read_text(encoding="utf-8"))
        key = next(key for key in contents if key.startswith("auto-edit.workspace.dock.v1:"))
        return json.loads(contents[key])


def native_editor(args, case_dir):
    session = NativeEditor(args, case_dir)
    try:
        with X11Input(session.windows[0]["handle"]) as keyboard:
            width, height = EDITOR_CASE_WINDOW
            session.call("autoui_keyboard", key="n", modifiers=["ctrl"])
            until = time.monotonic() + 1.5
            while time.monotonic() < until:
                if json.loads(session.storage.read_text(encoding="utf-8")).get("vm.window_inner_width") == str(width):
                    break
                time.sleep(.04)
            keyboard.move(width - 26, height - 11)
            keyboard.button(True)
            keyboard.button(False)
            session.wait_state(lambda state: 'title_active: "untitled.at"' in state and "console_open: true" in state)
            keyboard.move(400, 185)
            keyboard.button(True)
            keyboard.button(False)
            for character in "draft":
                keyboard.key(character)
            session.wait_state(lambda state: "col: 6 (int)" in state and "edits: 5 (int)" in state)
            session.press("移动 编辑")
            destinations = session.wait(lambda tree: "移到右侧" in tree, timeout=1.5)
            target = re.search(r'button #(vnode_\d+) "移到右侧"', destinations)
            assert target
            session.call("autoui_action", element_id=target[1], action="press")
            session.wait_state(lambda state: "dock_revision: 2 (int)" in state)
            moved_edges = wait_dividers(session, case_dir / "editor-after-move.png", lambda edges: len(edges) == 2)
            moved_layout = session.stored_layout()
            editor_group = next(node for node in moved_layout["nodes"] if node.get("active") == "editor")
            assert any(node.get("axis") == "horizontal" and node.get("children") == ["files", editor_group["id"]]
                       for node in moved_layout["nodes"])
            keyboard.move(width - 26, height - 11)
            keyboard.button(True)
            keyboard.button(False)
            hidden = session.wait_state(lambda state: "dock_revision: 3 (int)" in state
                                        and "console_open: false" in state)
            assert 'title_active: "untitled.at"' in hidden and "col: 6 (int)" in hidden and "edits: 5 (int)" in hidden
            assert "console" in session.stored_layout()["hidden"]
            keyboard.button(True)
            keyboard.button(False)
            restored = session.wait_state(lambda state: "dock_revision: 4 (int)" in state
                                          and "console_open: true" in state)
            assert 'title_active: "untitled.at"' in restored and "col: 6 (int)" in restored and "edits: 5 (int)" in restored
            assert "console" not in session.stored_layout()["hidden"]
            keyboard.key("End")
            keyboard.key("x")
            session.wait_state(lambda state: "col: 7 (int)" in state and "edits: 6 (int)" in state)

        session.press("撤销")
        undo = session.wait_state(lambda state: 'src_active: "draft"' in state and "col: 6 (int)" in state)
        assert 'title_active: "untitled.at"' in undo
        assert '"*"' in session.snapshot(), "The document should remain dirty after the second edit is undone"
        (case_dir / "undo.txt").write_text(undo, encoding="utf-8")
        layout = session.stored_layout()
        assert any(node.get("active") == "editor" and node["id"] == editor_group["id"] for node in layout["nodes"])
        stored_console(layout)
        session.close()
    except Exception:
        if not session.log.closed:
            session.cleanup_failure()
        raise
    return {"undo_text": "draft", "focus_preserved": True, "dirty": True, "layout": layout,
            "dirty_buffer_hidden_and_restored": {"text": "draft", "column": 6},
            "original_status_console_button": True, "window_size": [width, height],
            "painted_dividers": moved_edges, "storage_path": str(session.storage), "closed_port": session.port}


def native_editor_reopen(args, case_dir):
    shutil.copy2(args.resume_storage, case_dir / "storage.json")
    session = NativeEditor(args, case_dir)
    try:
        session.wait(lambda tree: "移动 控制台" in tree, timeout=1.5)
        layout = session.stored_layout()
        assert "console" not in layout["hidden"] and "draft" not in json.dumps(layout)
        fresh = session.wait_state(lambda state: 'title_active: "main.at"' in state)
        assert "edits: 0 (int)" in fresh and 'src_active: "draft"' not in fresh
        session.press("视图")
        session.wait(lambda tree: "切换 Console" in tree, timeout=1.5)
        session.press("切换 Console")
        session.wait_state(lambda state: "console_open: false" in state)
        session.press("面板")
        session.wait(lambda tree: "恢复 控制台" in tree, timeout=1.5)
        session.press("恢复 控制台")
        session.wait_state(lambda state: "console_open: true" in state)
        session.close()
    except Exception:
        if not session.log.closed:
            session.cleanup_failure()
        raise
    return {"stored_layout": layout, "fresh_document": True, "original_console_menu": True,
            "console_hidden_and_restored": True,
            "closed_port": session.port}


def native_editor_invalid_layout(args, case_dir):
    app = args.out_dir / "source" / "auto-ui" / EDITOR
    key = f"auto-edit.workspace.dock.v1:{app}"
    invalid = json.dumps({"version": 2, "root": None, "nodes": [], "hidden": []})
    storage = case_dir / "storage.json"
    storage.write_text(json.dumps({key: invalid}), encoding="utf-8")
    session = NativeEditor(args, case_dir)
    try:
        fallback = session.wait(lambda tree: "unsupported_layout_version" in tree, timeout=1.5)
        assert "EXPLORER" in fallback and "移动 编辑" in fallback and "移动 控制台" not in fallback
        assert json.loads(storage.read_text(encoding="utf-8"))[key] == invalid
        session.call("autoui_keyboard", key="j", modifiers=["ctrl"])
        session.wait_state(lambda state: "dock_revision: 1 (int)" in state and "console_open: true" in state)
        recovered = session.wait(lambda tree: "移动 控制台" in tree and "unsupported_layout_version" not in tree,
                                 timeout=1.5)
        assert "移动 编辑" in recovered and "EXPLORER" in recovered
        layout = session.stored_layout()
        stored_console(layout)
        session.close()
    except Exception:
        if not session.log.closed:
            session.cleanup_failure()
        raise
    return {"invalid_storage_preserved_until_action": True, "original_console_shortcut_recovered": True,
            "layout": layout, "closed_port": session.port}


def vue_drag(page, case_dir):
    notes = page.get_by_placeholder("工作台笔记")
    notes.fill("移动时保留输入与焦点")

    def button(name):
        return page.get_by_role("button", name=name, exact=True)

    grip = button("笔记").locator("..").locator(".cursor-grab").bounding_box()
    target = button("属性").locator("../../..").bounding_box()
    original = notes.bounding_box()
    assert grip and target and original

    def drag(cancel):
        page.mouse.move(grip["x"] + grip["width"] / 2, grip["y"] + grip["height"] / 2)
        page.mouse.down()
        button("取消拖动").wait_for(timeout=1200)
        page.mouse.move(target["x"] + 24, target["y"] + 100, steps=6)
        if cancel:
            page.keyboard.press("Escape")
            button("取消拖动").wait_for(state="hidden", timeout=1200)
        page.mouse.up()

    drag(True)
    assert page.evaluate("key => localStorage.getItem(key)", STORAGE_KEY) is None
    drag(False)
    page.wait_for_function("""selector => document.querySelector(selector).getBoundingClientRect().x > 600""",
                           arg='textarea[placeholder="工作台笔记"]', timeout=2000)
    moved = notes.bounding_box()
    assert moved["x"] > original["x"] + 300
    assert notes.input_value() == "移动时保留输入与焦点"
    assert notes.evaluate("node => document.activeElement === node")
    layout = page.evaluate("(key) => JSON.parse(localStorage.getItem(key))", STORAGE_KEY)
    moved_group = next(node for node in layout["nodes"] if node.get("active") == "notes")
    assert any(node.get("axis") == "horizontal" and node.get("children") == [moved_group["id"], "properties"]
               for node in layout["nodes"])

    page.set_viewport_size({"width": 420, "height": 560})
    selector = "[data-scroll-ctl] [data-reka-scroll-area-viewport]"
    scroll = page.locator(selector)
    page.wait_for_function("""selector => {
      const node = document.querySelector(selector)
      return node && node.scrollWidth > node.clientWidth && node.clientWidth <= 420
    }""", arg=selector, timeout=2000)
    button("移动 属性").scroll_into_view_if_needed(timeout=2000)
    assert scroll.evaluate("node => node.scrollLeft > 0")
    button("扩大分割 3").scroll_into_view_if_needed(timeout=2000)
    button("扩大分割 3").focus()
    page.screenshot(path=case_dir / "narrow.png")

    page.set_viewport_size({"width": 1280, "height": 800})
    button("重置布局").click()
    page.wait_for_function("""selector => document.querySelector(selector).getBoundingClientRect().x < 300""",
                           arg='textarea[placeholder="工作台笔记"]', timeout=2000)
    button("移动 笔记").click()
    targets = button("移到左侧")
    assert targets.count() == 3
    targets.last.focus()
    page.screenshot(path=case_dir / "move-menu.png")
    page.keyboard.press("Enter")
    page.wait_for_function("([key, candidate]) => JSON.stringify(JSON.parse(localStorage.getItem(key))) === candidate",
                           arg=[STORAGE_KEY, json.dumps(layout, ensure_ascii=False, separators=(",", ":"))],
                           timeout=2000)
    assert notes.input_value() == "移动时保留输入与焦点"
    return {"before": original, "moved": moved, "focused": True, "cancelled_without_write": True,
            "menu_and_drag_equivalent": True, "layout": layout}


def vue_resize(page, case_dir):
    note = page.get_by_placeholder("工作台笔记")
    note.wait_for(timeout=2500)
    splitter = '[class~="bg-border"][class~="hover:bg-primary"]'
    handle = page.locator(splitter).first

    def button(name):
        return page.get_by_role("button", name=name, exact=True)

    def storage():
        return page.evaluate("key => localStorage.getItem(key)", STORAGE_KEY)

    def edges():
        return page.locator(splitter).evaluate_all("nodes => nodes.map(node => node.getBoundingClientRect().x)")

    def wait_edges(expected):
        page.wait_for_function("""([selector, expected]) =>
            JSON.stringify([...document.querySelectorAll(selector)].map(node => node.getBoundingClientRect().x))
            === JSON.stringify(expected)
        """, arg=[splitter, expected], timeout=2200)

    def start_resize(delta):
        box = handle.bounding_box()
        assert box and box["width"] == 7, box
        x, y = box["x"] + box["width"] / 2, box["y"] + 90
        page.mouse.move(x, y)
        page.mouse.down()
        button("取消拖动").wait_for(timeout=1500)
        if delta:
            page.mouse.move(x + delta, y, steps=5)

    def release():
        page.mouse.up()
        button("取消拖动").wait_for(state="hidden", timeout=1500)

    original = edges()
    start_resize(0)
    release()
    assert storage() is None and edges() == original
    page.set_viewport_size({"width": 602, "height": 560})
    wait_edges([160, 407])
    assert note.bounding_box()["width"] == 238
    start_resize(-130)
    release()
    button("缩小分割 1").click()
    assert storage() is None and edges() == [160, 407]
    page.set_viewport_size({"width": 1280, "height": 800})
    wait_edges(original)

    # The reset creates a new application revision while a physical drag is active.
    start_resize(36)
    button("重置布局").dispatch_event("click")
    button("取消拖动").wait_for(state="hidden", timeout=1500)
    reset = storage()
    assert reset is not None
    page.mouse.up()
    assert storage() == reset and edges() == original

    start_resize(36)
    release()
    page.wait_for_function("""([selector, original]) =>
        document.querySelector(selector).getBoundingClientRect().x >= original + 35
    """, arg=[splitter, original[0]], timeout=1500)
    moved = edges()
    assert 35 <= moved[0] - original[0] <= 37
    saved_three = storage()
    layout = json.loads(saved_three)
    split = next(node for node in layout["nodes"] if node["id"] == layout["root"])
    assert len(split["weights"]) == 3 and sum(split["weights"]) == 10000
    page.reload()
    wait_edges(moved)
    assert storage() == saved_three

    button("隐藏 属性").click()
    page.set_viewport_size({"width": 660, "height": 560})
    wait_edges([160])
    button("面板").click()
    button("恢复 控制台").click()
    page.get_by_text("工作区已就绪", exact=True).wait_for(timeout=1500)
    wait_edges([180])
    before_two = edges()
    start_resize(420)
    release()
    wait_edges([413])
    assert note.bounding_box()["width"] == 238
    saved_two = storage()
    layout = json.loads(saved_two)
    stored_console(layout)
    assert "details" in layout["hidden"]
    split = next(node for node in layout["nodes"] if node["id"] == layout["root"])
    assert len(split["weights"]) == 2 and sum(split["weights"]) == 10000
    page.reload()
    wait_edges([413])
    assert storage() == saved_two and note.bounding_box()["width"] == 238
    return {"three_before": original, "three_minimum": [160, 407], "three_restored": moved,
            "two_before": before_two, "two_restored": [413], "layout": layout,
            "zero_delta_and_minimum_without_write": True, "external_revision_cancelled": True}


def vue_recovery(page, case_dir):
    def button(name):
        return page.get_by_role("button", name=name, exact=True)

    for title in ("文件", "属性"):
        hide = button(f"隐藏 {title}")
        hide.click()
        hide.wait_for(state="hidden", timeout=1500)
    button("预览").click()
    hide = button("隐藏 预览")
    hide.wait_for(timeout=1800)
    hide.click()
    hide.wait_for(state="hidden", timeout=1500)
    page.set_viewport_size({"width": 320, "height": 560})
    button("面板").click()
    console = button("恢复 控制台")
    viewport = console.locator("xpath=ancestor::*[@data-reka-scroll-area-viewport][1]")
    console.scroll_into_view_if_needed(timeout=1800)
    sizes = viewport.evaluate("node => [node.clientWidth, node.scrollWidth, node.scrollLeft]")
    assert sizes[0] <= 320 and sizes[1] > 320 and sizes[2] > 0, sizes
    assert page.evaluate("document.documentElement.scrollWidth") == 320
    console.focus()
    page.screenshot(path=case_dir / "narrow-recovery.png")
    page.keyboard.press("Enter")
    page.get_by_text("工作区已就绪", exact=True).wait_for(timeout=1500)
    return {"menu_viewport_content_and_scroll": sizes, "last_hidden_panel_recovered": True}


def vue_isolation(page, case_dir):
    def button(name):
        return page.get_by_role("button", name=name, exact=True)

    def text(name):
        return page.get_by_text(name, exact=True)

    button("笔记甲计数").click()
    text("笔记甲计数 1").wait_for(timeout=1500)
    button("切换甲禁用").click()
    assert button("重置布局").first.is_disabled() and button("重置布局").last.is_enabled()
    page.screenshot(path=case_dir / "disabled.png")
    button("切换甲禁用").click()
    old = button("移动 便笺甲").element_handle()
    button("隐藏 便笺甲").click()
    text("编辑甲内容").wait_for(timeout=1500)
    assert not old.evaluate("node => node.isConnected")
    assert button("隐藏 编辑甲").count() == 0 and text("笔记乙计数 0").is_visible()
    button("面板").first.click()
    button("恢复 便笺甲").click()
    text("笔记甲计数 1").wait_for(timeout=1500)
    button("循环布局").click()
    text("工作区布局错误（invalid_layout）").wait_for(timeout=1500)
    button("未提供的插槽").click()
    text("工作区布局错误（invalid_slot）").wait_for(timeout=1500)
    assert text("笔记甲计数 1").is_visible() and text("笔记乙计数 0").is_visible()
    assert text("甲修订 2").is_visible() and text("乙修订 0").is_visible()
    page.screenshot(path=case_dir / "invalid-slot.png")
    button("隐藏甲的全部面板").click()
    button("恢复 便笺甲").wait_for(timeout=1500)
    assert not text("笔记甲计数 1").is_visible() and text("笔记乙计数 0").is_visible()
    page.screenshot(path=case_dir / "all-hidden.png")
    button("恢复 便笺甲").click()
    text("笔记甲计数 1").wait_for(timeout=1500)
    return {"same_ids_isolated": True, "local_state_retained": True, "disabled_isolated": True,
            "all_hidden_recovered": True, "rejected": ["invalid_layout", "invalid_slot"]}


def vue_workbench(args, case_dir):
    from playwright.sync_api import sync_playwright

    site = vue_project(args) / "dist"
    handler = functools.partial(http.server.SimpleHTTPRequestHandler, directory=site)
    with http.server.ThreadingHTTPServer(("127.0.0.1", 0), handler) as server:
        thread = threading.Thread(target=server.serve_forever, daemon=True)
        thread.start()
        try:
            with sync_playwright() as playwright:
                browser = playwright.chromium.launch()
                try:
                    page = browser.new_page(viewport={"width": 1280, "height": 800})
                    page.set_default_timeout(2500)
                    errors = []
                    page.on("pageerror", lambda error: errors.append(str(error)))
                    page.goto(f"http://127.0.0.1:{server.server_port}")
                    scenarios = {"drag": vue_drag, "resize": vue_resize, "isolation": vue_isolation,
                                 "narrow-recovery": vue_recovery}
                    if args.case in scenarios:
                        result = scenarios[args.case](page, case_dir)
                        assert not errors, errors
                        return result
                    notes = page.get_by_placeholder("工作台笔记")
                    notes.wait_for(timeout=3500)
                    box = notes.bounding_box()
                    # The registered minimum applies to the pane, which has a 1px border.
                    assert box and box["width"] >= 238 and box["height"] >= 158, box
                    notes.fill("独立笔记草稿")
                    page.get_by_role("button", name="面板", exact=True).click()
                    page.get_by_role("button", name="恢复 控制台", exact=True).click()
                    console = page.get_by_text("工作区已就绪", exact=True)
                    console.wait_for(timeout=3000)
                    assert notes.input_value() == "独立笔记草稿"
                    layout = page.evaluate("(key) => JSON.parse(localStorage.getItem(key))", STORAGE_KEY)
                    stored_console(layout)
                    page.reload()
                    console.wait_for(timeout=3000)
                    page.screenshot(path=case_dir / "restored.png")
                    assert not errors, errors
                finally:
                    browser.close()
        finally:
            server.shutdown()
            thread.join()
    return {"note_bounds": box, "layout": layout, "reloaded": True}


def main():
    started = time.perf_counter()
    parser = argparse.ArgumentParser(description=__doc__)
    parser.add_argument("--auto-bin", required=True, type=lambda value: Path(value).resolve())
    parser.add_argument("--ui-tool-bin", required=True, type=lambda value: Path(value).resolve())
    parser.add_argument("--out-dir", required=True, type=lambda value: Path(value).resolve())
    parser.add_argument("--backend", required=True, choices=("native", "vue"))
    invalid_cases = ("bad-version", "unknown-panel", "bad-weights", "duplicate-id")
    parser.add_argument("--case", choices=("restore", "drag", "resize", "reopen", "isolation", "editor", "narrow-recovery",
                                           "editor-reopen", "editor-invalid-layout", *invalid_cases), default="restore")
    parser.add_argument("--resume-storage", type=Path)
    parser.add_argument("--prepare", action="store_true")
    args = parser.parse_args()
    cases = {"native": {"restore": native_workbench, "reopen": native_reopen, "isolation": native_isolation,
                         **dict.fromkeys(invalid_cases, native_invalid_layout)},
             "vue": {name: vue_workbench for name in ("restore", "drag", "resize", "isolation", "narrow-recovery")}}
    if os.name != "nt":
        cases["native"].update(drag=native_drag, resize=native_drag, editor=native_editor,
                               **{"editor-reopen": native_editor_reopen,
                                  "editor-invalid-layout": native_editor_invalid_layout})
    if args.case not in cases[args.backend]:
        parser.error(f"Case {args.case} is unavailable on the {args.backend} backend")
    if args.prepare:
        args.out_dir.mkdir(parents=True, exist_ok=True)
        prepare(args)
        return
    if args.case in ("reopen", "editor-reopen") and not args.resume_storage:
        parser.error("The reopen case requires the previous case's storage artifact")
    manifest = args.out_dir / "prepared.json"
    if not manifest.is_file():
        raise RuntimeError("Preparation is missing. Run --prepare with the selected app and tools.")
    prepared = json.loads(manifest.read_text(encoding="utf-8"))
    if prepared != fingerprints(args):
        raise RuntimeError("Preparation is stale: app, tool or generated Vue bundle changed")
    prepared["runner"] = {
        "python": sys.version,
        "platform": sys.platform,
        "scripts": {file: sha(Path(__file__).with_name(file))
                    for file in ("verify_dock_layout.py", "verify_file_dialog.py", "verify_media_player.py")},
    }
    if args.backend == "native" and os.name != "nt":
        prepared["runner"]["display"] = "X11"
        prepared["runner"]["mesa_software_threads"] = os.environ.get("LP_NUM_THREADS")
    if args.resume_storage:
        prepared["resume_storage"] = {"path": str(args.resume_storage), "sha256": sha(args.resume_storage)}
    case_dir = Path(tempfile.mkdtemp(prefix="workbench-", dir=args.out_dir))
    ready = time.perf_counter()
    run = cases[args.backend][args.case]
    result = run(args, case_dir)
    elapsed = time.perf_counter() - started
    receipt = dict(plan="PLAN-093", revision=2, case=f"workbench_{args.case}", seconds=elapsed,
                   verification_seconds=ready - started, execution_and_cleanup_seconds=elapsed - (ready - started),
                   materials=prepared, observed=result)
    (case_dir / "receipt.json").write_text(json.dumps(receipt, ensure_ascii=False, indent=2), encoding="utf-8")
    assert elapsed <= CASE_BUDGET_SECONDS, f"Product case exceeded {CASE_BUDGET_SECONDS}s: {elapsed:.6f}s"
    print(json.dumps(receipt, ensure_ascii=True))


if __name__ == "__main__":
    main()

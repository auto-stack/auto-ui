"""Exercise the packaged workbench through the native VM or generated Vue."""

import argparse
import ctypes
import functools
import http.server
import json
import os
from pathlib import Path
import re
import shutil
import subprocess
import tempfile
import threading
import time

from verify_file_dialog import Session, free_port, owned_tree, sha, windows_for


REPO = Path(__file__).resolve().parents[2]
WORKBENCH = "examples/dock-workbench"
ISOLATION = "tests/product/fixtures/dock-layout"
INPUTS = (WORKBENCH, ISOLATION, "packages/dock-layout")
STORAGE_KEY = "dock-workbench.primary.v1"
CASE_BUDGET_SECONDS = 10


def source_hashes():
    return {
        file.relative_to(REPO).as_posix(): sha(file)
        for path in INPUTS
        for file in sorted((REPO / path).rglob("*.at"))
        if not any(part in {".am", ".auto", "gen"} for part in file.relative_to(REPO / path).parts)
    }


def fingerprints(args):
    return {
        "backend": args.backend,
        "app": ISOLATION if args.case == "isolation" else WORKBENCH,
        "tools": {"auto": sha(args.auto_bin), "ui": sha(args.ui_tool_bin)},
        "source": source_hashes(),
    }


def prepare(args):
    for path in INPUTS:
        shutil.copytree(REPO / path, args.out_dir / "source" / path, dirs_exist_ok=True,
                        ignore=shutil.ignore_patterns("gen", "node_modules", ".auto", ".am"))
    if args.backend == "vue":
        env = dict(os.environ, AUTO_UI_TOOL_BIN=str(args.ui_tool_bin))
        app = args.out_dir / "source" / (ISOLATION if args.case == "isolation" else WORKBENCH)
        generated = app / "gen/front/vue"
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
        if os.name != "nt":
            env.pop("WAYLAND_DISPLAY", None)
        self.command = [str(args.auto_bin), "run", "-r", "vm"]
        self.process = subprocess.Popen(
            self.command, cwd=args.out_dir / "source" / app, env=env, stdout=self.log,
            stderr=subprocess.STDOUT,
            creationflags=subprocess.CREATE_NO_WINDOW if os.name == "nt" else 0,
        )
        self.owned = {self.process.pid}
        try:
            if app == ISOLATION:
                self.wait(lambda tree: "笔记甲计数" in tree and "笔记乙计数" in tree, timeout=6)
            else:
                self.wait(lambda tree: "停靠工作台" in tree and "工作台笔记" in tree, timeout=6)
            self.owned |= set(owned_tree(self.process.pid))
            self.windows = windows_for(self.owned)
            assert self.windows, "No native window belongs to the VM session"
        except Exception:
            self.cleanup_failure()
            raise

    def press(self, label):
        if label != "退出夹具":
            return super().press(label)
        if os.name == "nt":
            # Wait for the last handler and paint before closing the live window.
            self.call("autoui_state")
            windows = windows_for(self.owned)
            assert len(windows) == 1, windows
            wnd = ctypes.c_void_p(windows[0]["handle"])
            result = ctypes.c_size_t()
            ctypes.windll.user32.SendMessageTimeoutW(wnd, 0x0010, 0, 0, 2, 1000, ctypes.byref(result))
            assert self.process.wait(timeout=3) == 0, "Window close request failed"
            return
        try:
            super().press("退出工作台")
        except TimeoutError:
            if self.process.poll() != 0:
                raise
            self.trace.append({"quit": "exit 0 before the MCP response was flushed"})

    def bounds_snap(self):
        return self.call("autoui_snapshot", include_styles=False, include_bounds=True)


def stored_console(document):
    assert document["version"] == 1 and "console" not in document["hidden"], document
    group = next(node for node in document["nodes"] if node.get("active") == "console")
    assert "console" in group["panels"], group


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
        layout = json.loads(json.loads(session.storage.read_text(encoding="utf-8"))[STORAGE_KEY])
        stored_console(layout)
        snapshot = session.bounds_snap()
        (case_dir / "layout.txt").write_text(snapshot, encoding="utf-8")
        if os.name == "nt":
            from verify_media_player import Native

            Native.capture(session).save(case_dir / "restored.png")
        else:
            subprocess.run(["import", "-window", session.windows[0]["handle"], case_dir / "restored.png"],
                           check=True, timeout=2)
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


def native_bad_version(args, case_dir):
    invalid = '{"version":2,"root":null,"nodes":[],"hidden":[]}'
    storage_file = case_dir / "storage.json"
    storage_file.write_text(json.dumps({STORAGE_KEY: invalid}), encoding="utf-8")
    session = NativeWorkbench(args, case_dir, 1)
    try:
        session.wait(lambda tree: "unsupported_layout_version" in tree and "工作区文件" in tree)
        assert json.loads(storage_file.read_text(encoding="utf-8"))[STORAGE_KEY] == invalid
        session.press("重置布局")
        session.wait(lambda tree: "工作区文件" in tree and "unsupported_layout_version" not in tree)
        stored = json.loads(json.loads(storage_file.read_text(encoding="utf-8"))[STORAGE_KEY])
        assert stored["version"] == 1 and stored["hidden"] == ["console"], stored
        session.close()
    except Exception:
        if not session.log.closed:
            session.cleanup_failure()
        raise
    return {"restored_from_default": stored, "closed_port": session.port}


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


def vue_isolation(page):
    def button(name):
        return page.get_by_role("button", name=name, exact=True)

    def text(name):
        return page.get_by_text(name, exact=True)

    button("笔记甲计数").click()
    text("笔记甲计数 1").wait_for(timeout=1500)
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
    return {"same_ids_isolated": True, "local_state_retained": True, "rejected": ["invalid_layout", "invalid_slot"]}


def vue_workbench(args, case_dir):
    from playwright.sync_api import sync_playwright

    app = ISOLATION if args.case == "isolation" else WORKBENCH
    site = args.out_dir / "source" / app / "gen/front/vue/dist"
    handler = functools.partial(http.server.SimpleHTTPRequestHandler, directory=site)
    with http.server.ThreadingHTTPServer(("127.0.0.1", 0), handler) as server:
        thread = threading.Thread(target=server.serve_forever, daemon=True)
        thread.start()
        try:
            with sync_playwright() as playwright:
                browser = playwright.chromium.launch()
                try:
                    page = browser.new_page(viewport={"width": 1280, "height": 800})
                    errors = []
                    page.on("pageerror", lambda error: errors.append(str(error)))
                    page.goto(f"http://127.0.0.1:{server.server_port}")
                    if args.case == "drag":
                        result = vue_drag(page, case_dir)
                        assert not errors, errors
                        return result
                    if args.case == "isolation":
                        result = vue_isolation(page)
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
    parser = argparse.ArgumentParser(description=__doc__)
    parser.add_argument("--auto-bin", required=True, type=lambda value: Path(value).resolve())
    parser.add_argument("--ui-tool-bin", required=True, type=lambda value: Path(value).resolve())
    parser.add_argument("--out-dir", required=True, type=lambda value: Path(value).resolve())
    parser.add_argument("--backend", required=True, choices=("native", "vue"))
    parser.add_argument("--case", choices=("restore", "drag", "reopen", "bad-version", "isolation"), default="restore")
    parser.add_argument("--resume-storage", type=Path)
    parser.add_argument("--prepare", action="store_true")
    args = parser.parse_args()
    if args.prepare:
        args.out_dir.mkdir(parents=True, exist_ok=True)
        prepare(args)
        return
    cases = {"native": {"restore": native_workbench, "reopen": native_reopen, "bad-version": native_bad_version,
                         "isolation": native_isolation},
             "vue": {"restore": vue_workbench, "drag": vue_workbench, "isolation": vue_workbench}}
    if args.case not in cases[args.backend]:
        parser.error(f"Case {args.case} is unavailable on the {args.backend} backend")
    if args.case == "reopen" and not args.resume_storage:
        parser.error("The reopen case requires the previous case's storage artifact")
    prepared = json.loads((args.out_dir / "prepared.json").read_text(encoding="utf-8"))
    if prepared != fingerprints(args):
        raise RuntimeError("Preparation is stale for this source or tool")
    case_dir = Path(tempfile.mkdtemp(prefix="workbench-", dir=args.out_dir))
    run = cases[args.backend][args.case]
    started = time.perf_counter()
    result = run(args, case_dir)
    elapsed = time.perf_counter() - started
    assert elapsed <= CASE_BUDGET_SECONDS, f"Product case exceeded {CASE_BUDGET_SECONDS}s: {elapsed:.3f}s"
    receipt = dict(plan="PLAN-093", revision=2, case=f"workbench_{args.case}", seconds=elapsed,
                   materials=prepared, observed=result)
    (case_dir / "receipt.json").write_text(json.dumps(receipt, ensure_ascii=False, indent=2), encoding="utf-8")
    print(json.dumps(receipt, ensure_ascii=True))


if __name__ == "__main__":
    main()

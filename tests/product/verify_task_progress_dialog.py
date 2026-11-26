"""PLAN-095 TaskProgressDialog product checks (native VM / Vue).

One case per process so every case carries its own startup, actions, readback
and cleanup inside the 10-second gate. Both backends share the case bodies:
they drive ordinary controls through the backend's real MCP provider and read
the application's own state back from the page. The task is always advanced by
the consumer's event loop; nothing here calls a component handler, edits
component state or replays a stale node id.
"""

import argparse
import base64
import json
import os
import platform
import re
import subprocess
import sys
import time
import urllib.error
from pathlib import Path

import tag_input_preview
from verify_file_dialog import windows_for
from verify_prompt_dialog import WindowsProcesses
from verify_tag_input import (
    BrowserMcp, PREVIEW_SERVER, available_port, digest, native_call,
    port_bindable, stop_tree,
)

PLAN = "PLAN-095"
REVISION = 3
REPOSITORY = Path(__file__).resolve().parents[2]
PREVIEW_RECEIPT = "task-progress-preview.json"
ACTION_LIMIT = 15.0
EXIT_LIMIT = 30.0
TITLE_A = "校验导入记录"
TITLE_B = "逐项发现记录"
CANCEL = "取消任务"
LOCKED = "已请求取消，等待任务响应"
CANCELLING = "正在取消"
CLOSE = "关闭"


class CheckFailure(AssertionError):
    """A case assertion failed against real evidence."""


class ExpectedActionFailure(AssertionError):
    """The negative control: MCP refused an action, as the case demanded."""


def requires(condition, message, evidence=""):
    if not condition:
        raise CheckFailure(f"{message}\n{str(evidence)[-2500:]}")


def refused(port):
    """The same MCP method that served the gate must now be refused."""
    try:
        native_call(port, "autoui_snapshot", timeout=1.0)
    except (urllib.error.URLError, OSError):
        return True
    return False


class Readback:
    """Values read from the example application's two owner panels."""

    def __init__(self, snapshot):
        self.text = snapshot
        first = snapshot.find("任务读回")
        second = snapshot.find("发现任务读回")
        self.task_text = snapshot[first:second] if 0 <= first < second else snapshot[first:]
        self.discovery_text = snapshot[second:] if second >= 0 else ""
        self.task = re.search(r"任务 (\S+)\s*(run-\d+)? 状态 (\w+)", self.task_text)
        self.counts = re.search(r"完成 (\d+)/(\d+) 成功 (\d+) 失败 (\d+)", self.task_text)
        self.output = re.search(r"接受记录 ?([^\n\"]*)", self.task_text)
        self.unstarted_match = re.search(r"未执行 ?([^\n\"]*)", self.task_text)
        self.errors = re.search(r"配置错误通知 (\d+) 次", snapshot)
        self.trace_match = re.search(r"trace ?([^\n\"]*)", self.task_text)
        self.discovery = re.search(
            r"任务 discovery\s*(run-\d+)? 状态 (\w+) 已发现 (\d+) 成功 (\d+) 失败 (\d+)",
            self.discovery_text)
        self.discovery_trace_match = re.search(r"trace ?([^\n\"]*)", self.discovery_text)
        self.discovery_unstarted_match = re.search(r"未执行 ?([^\n\"]*)", self.discovery_text)

    @property
    def state(self):
        return self.task.group(3) if self.task else None

    @property
    def run(self):
        return (self.task.group(2) or "") if self.task else None

    @property
    def completed(self):
        return int(self.counts.group(1)) if self.counts else None

    @property
    def total(self):
        return int(self.counts.group(2)) if self.counts else None

    @property
    def succeeded(self):
        return int(self.counts.group(3)) if self.counts else None

    @property
    def failed(self):
        return int(self.counts.group(4)) if self.counts else None

    @property
    def accepted(self):
        return self.output.group(1).strip() if self.output else ""

    @property
    def unstarted(self):
        return self.unstarted_match.group(1).strip() if self.unstarted_match else ""

    @property
    def error_count(self):
        return int(self.errors.group(1)) if self.errors else None

    @property
    def trace(self):
        return self.trace_match.group(1).strip() if self.trace_match else ""

    @property
    def discovery_trace(self):
        return self.discovery_trace_match.group(1).strip() if self.discovery_trace_match else ""

    @property
    def discovery_unstarted(self):
        return self.discovery_unstarted_match.group(1).strip() if self.discovery_unstarted_match else ""

    @property
    def discovery_state(self):
        return self.discovery.group(2) if self.discovery else None


def indent_of(line):
    return len(line) - len(line.lstrip())


# ---------------------------------------------------------------------------
# Native VM session: real window, live autoui MCP tree, owned process.
# ---------------------------------------------------------------------------

class NativeTaskSession:
    backend = "native"
    provider = "autoui MCP (auto-ui-tool, merged native VM)"

    def __init__(self, auto_bin, tool_bin, app_dir, out_dir, log, journal, startup_timeout, **_):
        self.out_dir = Path(out_dir)
        self.log = log
        self.journal = journal
        self.port = available_port()
        self.last_snapshot = ""
        self.exit_mode = None
        env = {
            **os.environ,
            "AUTOUI_MCP_PORT": str(self.port),
            "AUTO_UI_TOOL_BIN": str(tool_bin),
            "AUTO_VM_STORAGE_FILE": str(self.out_dir / "vm-storage.json"),
        }
        self.process = subprocess.Popen(
            [str(auto_bin), "run", "-r", "vm"],
            cwd=str(app_dir), env=env, stdout=log, stderr=log, text=True,
        )
        try:
            self.wait_ready(startup_timeout)
            deadline = time.monotonic() + startup_timeout
            windows = []
            while time.monotonic() < deadline:
                owned = WindowsProcesses().owned(self.process.pid)
                windows = windows_for(set(owned) | {self.process.pid})
                if windows:
                    break
                requires(self.process.poll() is None, "the native application exited before showing a window", self.tail())
                time.sleep(0.2)
            requires(windows, "no owned native window for the launched application", self.tail())
            self.identity = {"front_pid": self.process.pid, "owned": sorted(owned),
                             "window": dict(windows[0])}
        except BaseException:
            stop_tree(self.process)
            raise

    def tail(self):
        with open(self.log.name, encoding="utf-8", errors="replace") as stream:
            return stream.read()[-2000:]

    def wait_ready(self, startup_timeout):
        deadline = time.monotonic() + startup_timeout
        last = ""
        while time.monotonic() < deadline:
            try:
                last = self.call("autoui_snapshot")
                if "vnode_" in last:
                    return
            except (urllib.error.URLError, OSError):
                pass
            time.sleep(0.2)
        raise CheckFailure(
            f"native application exposed no live tree within {startup_timeout}s\n{last[-1500:]}")

    def call(self, tool, **arguments):
        started = time.monotonic()
        result = native_call(self.port, tool, timeout=ACTION_LIMIT, **arguments)
        self.journal.write(json.dumps({
            "t": round(started, 3), "request": {"tool": tool, "arguments": arguments},
            "seconds": round(time.monotonic() - started, 3), "result": result[:40000],
        }, ensure_ascii=False) + "\n")
        self.journal.flush()
        return result

    def snapshot(self):
        self.last_snapshot = self.call("autoui_snapshot")
        return self.last_snapshot

    def buttons(self, label):
        """Visible buttons with exactly this name, in tree order."""
        found = []
        lines = self.last_snapshot.splitlines()
        for index, line in enumerate(lines):
            match = re.match(rf'\s*button #(vnode_\d+) "{re.escape(label)}" \{{\s*$', line)
            if not match:
                continue
            indent = indent_of(line)
            block = []
            for follower in lines[index + 1:]:
                if follower.strip() == "}" and indent_of(follower) <= indent:
                    break
                block.append(follower)
            found.append({"handle": match.group(1),
                          "disabled": any("disabled: true" in row for row in block)})
        return found

    def dialog(self, title):
        """The subtree holding the dialog title: its container and siblings."""
        lines = self.last_snapshot.splitlines()
        for index, line in enumerate(lines):
            if re.search(rf'text #vnode_\d+ "{re.escape(title)}"', line):
                # title -> header container -> the dialog card that also holds
                # the body and the footer.
                header = indent_of(line) - 2
                start = index
                while indent_of(lines[start]) != header:
                    start -= 1
                parent = header - 2
                while indent_of(lines[start]) > parent:
                    start -= 1
                end = index + 1
                while end < len(lines) and (not lines[end].strip() or indent_of(lines[end]) > parent):
                    end += 1
                return "\n".join(lines[start:end])
        return ""

    def press(self, handle):
        result = self.call("autoui_action", action="press", element_id=handle)
        if "status: ok" not in result:
            raise ExpectedActionFailure(f"native MCP refused the action\n{result[-1200:]}")
        return result

    def key(self, name):
        return self.call("autoui_keyboard", key=name)

    def scroll_results_to_end(self):
        panes = re.findall(r"scrollable #(vnode_\d+)", self.last_snapshot)
        requires(panes, "the results list has no scrollable pane", self.last_snapshot[-2000:])
        for _ in range(40):
            self.call("autoui_action", action="scroll", element_id=panes[-1], value=2400)
            if "R1000" in self.snapshot():
                return True
        return False

    def screenshot(self, name):
        """The native provider writes the capture under the application's own
        directory; the image is moved into this case's evidence directory so
        no artifact stays inside the application source."""
        out = self.out_dir / name
        result = self.call("autoui_screenshot")
        match = re.search(r"base64,([A-Za-z0-9+/=]+)", result)
        if match:
            out.write_bytes(base64.b64decode(match.group(1)))
            return out
        saved = re.search(r"Screenshot saved to: (.+?\.png)", result)
        requires(saved, "the native provider saved no screenshot", result[-800:])
        # Windows extended-length prefix (\?\) is accepted by Path as is.
        source = Path(saved.group(1).strip())
        requires(source.is_file(), "the reported screenshot file is missing", str(source))
        out.write_bytes(source.read_bytes())
        source.unlink()
        if not any(source.parent.iterdir()):
            source.parent.rmdir()
        return out

    def exit_through_page(self):
        """Leave through the application's own exit control (a normal exit)."""
        self.snapshot()
        controls = self.buttons("退出示例")
        requires(len(controls) == 1, "the page's own exit control is missing", self.last_snapshot[-1500:])
        try:
            self.press(controls[0]["handle"])
        except (urllib.error.URLError, OSError):
            # The application left before answering; the exit below is the proof.
            pass
        self.exit_mode = "page"

    def release(self):
        if self.exit_mode is None:
            stop_tree(self.process)
            self.exit_mode = "terminated"
        deadline = time.monotonic() + EXIT_LIMIT
        while self.process.poll() is None and time.monotonic() < deadline:
            time.sleep(0.1)
        requires(self.process.poll() is not None, "owned native application did not exit")
        if self.exit_mode == "page":
            requires(self.process.returncode == 0,
                     f"application exit code {self.process.returncode}", self.tail())
        requires(refused(self.port), "the gate's own MCP port still answers after exit")
        requires(port_bindable(self.port, retries=40, delay=0.2),
                 "the MCP port cannot be rebound after exit")
        forced = []
        deadline = time.monotonic() + 5.0
        remaining = WindowsProcesses().owned(*self.identity["owned"], self.process.pid)
        while remaining and time.monotonic() < deadline:
            time.sleep(0.1)
            remaining = WindowsProcesses().owned(*self.identity["owned"], self.process.pid)
        for pid in remaining:
            # Only a process confirmed as this session's own descendant is stopped.
            subprocess.run(["taskkill", "/PID", str(pid), "/T", "/F"], capture_output=True, timeout=5, check=False)
            forced.append(pid)
        requires(not WindowsProcesses().owned(*self.identity["owned"]),
                 "an owned process survived the forced stop")
        return {"owned_exited": True, "port_refused": True, "port_rebindable": True,
                "exit": self.exit_mode, "exit_code": self.process.returncode,
                "forced_owned": forced}


# ---------------------------------------------------------------------------
# Vue session: preview server, real browser page, Playwright MCP provider.
# ---------------------------------------------------------------------------

class VueTaskSession:
    backend = "vue"
    provider = "Playwright MCP"

    def __init__(self, tool_bin, app_dir, out_dir, log, journal, startup_timeout, mcp_config, **_):
        self.out_dir = Path(out_dir)
        self.journal = journal
        self.port = available_port()
        self.last_snapshot = ""
        self.exit_mode = "stdio-eof"
        self.mcp_log = open(out_dir / "browser-mcp.log", "w", encoding="utf-8", errors="replace")
        self.raw_log = open(out_dir / "browser-raw.log", "w", encoding="utf-8", errors="replace")
        self.browser = None
        self.process = subprocess.Popen(
            ["node", "--input-type=module", "--eval", PREVIEW_SERVER, str(self.port)],
            cwd=str(app_dir), env={**os.environ, "AUTO_UI_TOOL_BIN": str(tool_bin)},
            stdout=log, stderr=subprocess.STDOUT, text=True,
        )
        try:
            config = json.loads(Path(mcp_config).read_text(encoding="utf-8-sig"))
            self.browser = BrowserMcp(config, self.mcp_log, str(out_dir), raw_log=self.raw_log)
            self.browser.request("initialize", {
                "protocolVersion": "2024-11-05", "capabilities": {},
                "clientInfo": {"name": "verify-task-progress-dialog", "version": "1"},
            })
            self.browser.write({"method": "notifications/initialized"})
            listing = self.browser.request("tools/list", {}, timeout=ACTION_LIMIT)
            self.tool_names = sorted(tool["name"] for tool in listing["tools"])
            expected = f"http://127.0.0.1:{self.port}/"
            self.call("browser_navigate", url=expected)
            # The example declares a 420x560 window; the page is checked at it.
            self.call("browser_resize", width=420, height=560)
            deadline = time.monotonic() + startup_timeout
            while time.monotonic() < deadline and "开始校验" not in self.snapshot():
                time.sleep(0.2)
            requires("开始校验" in self.last_snapshot, "the Vue page did not render its controls",
                     self.last_snapshot[-1500:])
            self.identity = {"page_url": expected, "preview_pid": self.process.pid,
                             "browser_pid": self.browser.process.pid}
        except BaseException:
            self.abort()
            raise

    def call(self, name, **arguments):
        started = time.monotonic()
        result = self.browser.call(name, reply_timeout=ACTION_LIMIT, **arguments)
        self.journal.write(json.dumps({
            "t": round(started, 3), "request": {"tool": name, "arguments": arguments},
            "seconds": round(time.monotonic() - started, 3), "result": result[:40000],
        }, ensure_ascii=False) + "\n")
        self.journal.flush()
        return result

    def snapshot(self):
        self.last_snapshot = self.call("browser_snapshot")
        return self.last_snapshot

    def buttons(self, label):
        """Buttons with exactly this accessible name, in page order."""
        found = []
        for line in self.last_snapshot.splitlines():
            match = re.match(rf'\s*- button "{re.escape(label)}"((?: \[[^\]]+\])*)', line)
            if match:
                flags = match.group(1)
                ref = re.search(r"\[ref=(\w+)\]", flags)
                found.append({"handle": ref.group(1) if ref else None,
                              "disabled": "[disabled]" in flags,
                              "focused": "[active]" in flags})
        return found

    def dialog_is_active(self, title):
        """True when the dialog container itself holds the accessible focus."""
        return any(re.search(rf'- dialog "{re.escape(title)}" \[active\]', line)
                   for line in self.last_snapshot.splitlines())

    def dialog(self, title):
        """The dialog role node and everything under it."""
        lines = self.last_snapshot.splitlines()
        for index, line in enumerate(lines):
            if re.search(rf'- dialog "{re.escape(title)}"', line):
                indent = indent_of(line)
                end = index + 1
                while end < len(lines) and (not lines[end].strip() or indent_of(lines[end]) > indent):
                    end += 1
                return "\n".join(lines[index:end])
        return ""

    def press(self, handle):
        if not handle:
            raise ExpectedActionFailure("the provider exposes no actionable reference for this control")
        return self.call("browser_click", element=handle, target=handle)

    def key(self, name):
        return self.call("browser_press_key", key=name)

    def scroll_results_to_end(self):
        """A user wheel scroll over the results list, issued through the provider."""
        for _ in range(12):
            self.call("browser_run_code_unsafe", code=(
                "async (page) => { await page.getByText('项结果').first().hover();"
                " await page.mouse.wheel(0, 2400); }"))
            if "R1000" in self.snapshot():
                return True
        return False

    def screenshot(self, name):
        out = self.out_dir / name
        self.call("browser_take_screenshot", filename=name, filePath=str(out), fullPage=False)
        if not out.is_file():
            for candidate in self.out_dir.rglob(name):
                candidate.replace(out)
                break
        requires(out.is_file(), "the provider wrote no screenshot")
        return out

    def release(self):
        try:
            self.browser.close()
        finally:
            stop_tree(self.process)
            self.mcp_log.close()
            self.raw_log.close()
        deadline = time.monotonic() + EXIT_LIMIT
        while self.process.poll() is None and time.monotonic() < deadline:
            time.sleep(0.1)
        requires(self.process.poll() is not None, "the preview server did not exit")
        requires(self.browser.process.poll() is not None, "the browser MCP provider did not exit")
        requires(port_bindable(self.port, retries=40, delay=0.2),
                 "the preview port cannot be rebound after exit")
        return {"preview_exited": True, "provider_exited": True, "port_rebindable": True,
                "page_url": self.identity["page_url"]}

    def abort(self):
        try:
            if self.browser is not None:
                self.browser.close()
        except Exception:
            pass
        stop_tree(self.process)
        for stream in (self.mcp_log, self.raw_log):
            try:
                stream.close()
            except Exception:
                pass


# ---------------------------------------------------------------------------
# Shared helpers on top of the two sessions.
# ---------------------------------------------------------------------------

def wait_until(session, predicate, seconds, what, interval=0.06):
    """Bounded polling of the live tree; the last tree is kept as evidence."""
    deadline = time.monotonic() + seconds
    while True:
        snapshot = session.snapshot()
        readback = Readback(snapshot)
        if predicate(snapshot, readback):
            return snapshot, readback
        if time.monotonic() >= deadline:
            raise CheckFailure(f"timed out waiting for {what}\n{session.last_snapshot[-3000:]}")
        time.sleep(interval)


def control(session, label, last=False):
    session.snapshot()
    found = session.buttons(label)
    requires(found, f"no visible control named {label!r}", session.last_snapshot[-2500:])
    return found[-1] if last else found[0]


def press(session, label, last=False):
    """Press a control found in the current tree; one re-lookup covers a node
    that was rebuilt between the snapshot and the action."""
    target = control(session, label, last)
    requires(not target["disabled"], f"{label!r} must be enabled", session.last_snapshot[-2500:])
    try:
        return session.press(target["handle"])
    except ExpectedActionFailure as error:
        if "no longer exists" not in str(error):
            raise
        target = control(session, label, last)
        requires(not target["disabled"], f"{label!r} must be enabled", session.last_snapshot[-2500:])
        return session.press(target["handle"])


def running_past(session, completed, title=TITLE_A, seconds=8):
    return wait_until(
        session,
        lambda snap, rb: title in snap and rb.state == "running"
        and rb.completed is not None and rb.completed >= completed,
        seconds, f"{title} to pass {completed} items")


def dialog_requires(session, title, *texts):
    session.snapshot()
    block = session.dialog(title)
    requires(block, f"dialog {title!r} is not in the live tree", session.last_snapshot[-2500:])
    for text in texts:
        requires(text in block, f"dialog {title!r} lacks {text!r}", block)
    return block


def dialog_lacks(session, title, *texts):
    block = session.dialog(title)
    for text in texts:
        requires(text not in block, f"dialog {title!r} must not show {text!r}", block)
    return block


def at_fixture(session, snap, rb):
    """The 6/10 snapshot as shown by both the owner's page and the dialog."""
    return (rb.completed == 6 and rb.state == "running" and TITLE_A in snap
            and "5 成功、1 失败" in session.dialog(TITLE_A))


def starts_in(trace):
    return len(re.findall(r"start R\d\d;", trace))


# ---------------------------------------------------------------------------
# Case bodies. Each returns the step names it verified.
# ---------------------------------------------------------------------------

def case_progress_cancel(session):
    """J-01/J-02/J-04: fixture progress, one cancel request, owner-confirmed stop."""
    press(session, "开始校验")
    _, readback = wait_until(session, lambda snap, rb: at_fixture(session, snap, rb),
                             8, "the 6/10 fixture snapshot")
    wait_until(session, lambda snap, rb: "R06 的值不是非空正整数" in session.dialog(TITLE_A), 2,
               "the failure detail to join the snapshot")
    dialog_requires(session, TITLE_A, "6/10 完成", "5 成功、1 失败", "60%", "正在处理",
                    "R06 的值不是非空正整数")
    press(session, CANCEL)
    def unexecuted(rb):
        done = rb.completed or 0
        return "".join(f"R{index:02d}," for index in range(done + 1, 11))

    _, readback = wait_until(
        session,
        lambda snap, rb: rb.state == "cancelled" and "cancel-confirmed;" in rb.trace
        and 6 <= (rb.completed or 0) <= 10 and rb.unstarted == unexecuted(rb),
        6, "the owner to confirm the cancel")
    requires(readback.trace.count("cancel-requested;") == 1,
             "exactly one cancel request must reach the owner", readback.trace)
    requires("cancel-confirmed;" in readback.trace and "finish;" not in readback.trace, readback.trace)
    done = readback.completed
    requires(6 <= done <= 10, f"no item may start after the cancel request (completed={done})", readback.text)
    requires(readback.unstarted == unexecuted(readback),
             "the unexecuted list must be exactly the remaining fixture items", readback.text)
    requires(starts_in(readback.trace) == done, "the trace must hold one start per completed item", readback.trace)
    requires("hidden;" not in readback.trace, "an earlier run's hide threshold must not hide this task", readback.trace)
    # R06 is the only invalid record: accepted output doubles every started valid id.
    expected_output = "".join(f"{index * 2}," for index in range(1, done + 1) if index != 6)
    requires(readback.accepted == expected_output,
             "accepted records must be the real validation results", readback.text)
    dialog_requires(session, TITLE_A, "已取消", CLOSE)
    dialog_lacks(session, TITLE_A, CANCEL)
    before = readback.trace
    press(session, CLOSE)
    _, after = wait_until(session, lambda snap, rb: TITLE_A not in snap, 4, "the dialog to close")
    requires(after.trace == before and after.state == "cancelled",
             "closing the dialog must not restart or alter the task", after.text)
    if session.backend == "native":
        focus = system_focus(session, "after-close")
        requires(focus["focused"] and CLOSE not in focus["focused"],
                 "focus must return to a control of the parent page after closing", focus)
    else:
        # Closing returns the focus to an operable control of the parent page.
        session.snapshot()
        active = [line for line in session.last_snapshot.splitlines() if "[active]" in line]
        requires(active and "- dialog" not in active[0], "focus must return to the parent page after closing",
                 session.last_snapshot[-1500:])
        session.out_dir.joinpath("focus-after-close.txt").write_text("\\n".join(active), encoding="utf-8")
    session.screenshot("progress-cancel.png")
    return ["fixture-6-of-10", "cancel-once", "owner-confirms-stop", "unexecuted-listed",
            "accepted-from-validation", "no-stale-hide-threshold", "close-terminal",
            "focus-returns-to-page"]


def case_finish_failed(session):
    """J-01: the real failed terminal state; Escape never hides a running task."""
    press(session, "开始校验")
    running_past(session, 1)
    session.key("Escape")
    time.sleep(0.3)
    snapshot, readback = wait_until(session, lambda snap, rb: True, 0.5, "a tree after Escape")
    requires(TITLE_A in snapshot and readback.state == "running",
             "Escape must not hide a running task", snapshot[-2000:])
    _, readback = wait_until(session, lambda snap, rb: rb.state == "failed", 8, "the failed terminal state")
    dialog_requires(session, TITLE_A, "10/10 完成", "9 成功、1 失败", "100%", "任务失败",
                    "R06 的值不是非空正整数", CLOSE)
    dialog_lacks(session, TITLE_A, CANCEL)
    requires(readback.accepted == "2,4,6,8,10,14,16,18,20,",
             "accepted records must be the validation results", readback.text)
    if session.backend == "vue":
        requires(control(session, CLOSE)["focused"], "Close must hold focus once the task is terminal",
                 session.last_snapshot[-2000:])
    else:
        focus = system_focus(session, "terminal")
        requires(focus["focused"] == [CLOSE], "Close must hold focus once the task is terminal", focus)
    session.key("Escape")
    wait_until(session, lambda snap, rb: TITLE_A not in snap, 4, "Escape to close the terminal dialog")
    return ["escape-keeps-running", "failed-terminal", "terminal-focus-on-close",
            "escape-closes-terminal"]


def case_cancelling_state(session):
    """§5: an accepted request shows "cancelling", stays locked, then the owner confirms."""
    press(session, "开始慢速校验")
    running_past(session, 1)
    press(session, CANCEL)
    _, readback = wait_until(session, lambda snap, rb: rb.state == "cancelling", 4,
                             "the owner to publish cancelling")
    dialog_requires(session, TITLE_A, "正在取消")
    dialog_lacks(session, TITLE_A, CANCEL, "已取消", CLOSE)
    target = control(session, "正在取消")
    requires(target["disabled"], "Cancel must stay locked while cancelling", session.last_snapshot[-2000:])
    try:
        session.press(target["handle"])
    except ExpectedActionFailure:
        pass
    time.sleep(0.2)
    readback = Readback(session.snapshot())
    requires(readback.trace.count("cancel-requested;") == 1 and readback.state == "cancelling",
             "a locked control must not reach the owner again", readback.text)
    _, readback = wait_until(session, lambda snap, rb: rb.state == "cancelled", 8,
                             "the owner to confirm the stop")
    requires(readback.trace.count("cancel-requested;") == 1, readback.trace)
    return ["cancelling-published", "cancelling-caption", "cancelling-locked", "then-cancelled"]


def case_reject_cancel(session):
    """J-02: the owner rejects the cancel; the reason shows and Cancel can be retried."""
    press(session, "切换拒绝取消")
    press(session, "开始校验")
    running_past(session, 1)
    press(session, CANCEL)
    _, readback = wait_until(session, lambda snap, rb: "取消被拒绝：当前步骤不允许中断" in snap,
                             4, "the rejection message")
    requires("cancel-requested;" not in readback.trace and "cancel-confirmed;" not in readback.trace,
             "a rejected cancel must never stop the task", readback.text)
    dialog_requires(session, TITLE_A, "正在处理", CANCEL)
    press(session, CANCEL)
    _, readback = wait_until(session, lambda snap, rb: rb.trace.count("cancel-rejected;") == 2,
                             4, "the second rejected request")
    requires(rb_state_running(readback), "the task must keep running after rejections", readback.text)
    return ["rejection-shown", "cancel-retry", "owner-never-stopped"]


def rb_state_running(readback):
    return readback.state == "running"


def case_empty_task(session):
    """J-01: a determinate empty task succeeds with 0/0 and 100 percent."""
    press(session, "开始空任务")
    wait_until(session, lambda snap, rb: rb.state == "succeeded", 4, "the empty task to succeed")
    dialog_requires(session, TITLE_A, "0/0 完成", "100%", "任务已成功", CLOSE)
    dialog_lacks(session, TITLE_A, CANCEL)
    return ["empty-task-0-of-0", "empty-task-100-percent"]


def case_indeterminate(session):
    """J-01: an unknown total shows activity, never a fabricated percentage."""
    press(session, "开始发现")
    snapshot, _ = wait_until(session, lambda snap, rb: "项已完成，总量未知" in snap and TITLE_B in snap,
                             4, "the unknown-total label")
    requires("%" not in snapshot, "an unknown total must not show a percentage", snapshot[-2500:])
    dialog_requires(session, TITLE_B, "正在处理…", "总量未知", CANCEL)
    _, readback = wait_until(session, lambda snap, rb: rb.discovery_state == "failed", 8,
                             "the discovery task to fail on its invalid record")
    dialog_requires(session, TITLE_B, "6 项已完成", "5 成功、1 失败", "任务失败", CLOSE)
    dialog_lacks(session, TITLE_B, "%")
    return ["unknown-total-no-percent", "discovery-real-failure"]


def case_indeterminate_cancel(session):
    """J-02: cancel in the unknown-total mode is still confirmed by the owner."""
    press(session, "开始发现")
    # Cancel as soon as the unknown-total dialog offers its action: the short
    # fixture would otherwise finish before the request on a fast backend.
    wait_until(session, lambda snap, rb: TITLE_B in snap and rb.discovery_state == "running"
               and any(not item["disabled"] for item in session.buttons(CANCEL)), 4,
               "the unknown-total dialog's Cancel")
    press(session, CANCEL)
    _, readback = wait_until(
        session,
        lambda snap, rb: rb.discovery_state == "cancelled" and "cancel-confirmed;" in rb.discovery_trace,
        6, "the discovery task to be cancelled")
    requires(readback.discovery_trace.count("cancel-requested;") == 1,
             "exactly one discovery cancel request", readback.discovery_trace)
    requires(readback.discovery_unstarted.startswith("D0"),
             "the unexecuted discoveries must be listed", readback.discovery_text)
    dialog_requires(session, TITLE_B, "已取消", CLOSE)
    return ["indeterminate-cancel-owner-confirmed"]


def case_hide_reopen(session):
    """J-03: the owner hides the dialog mid-run; the run continues and reopening shows it."""
    press(session, "开始校验（中途隐藏）")
    deadline = time.monotonic() + 8
    hidden = None
    while time.monotonic() < deadline and hidden is None:
        snapshot = session.snapshot()
        readback = Readback(snapshot)
        if TITLE_A not in snapshot and readback.state == "running" and (readback.completed or 0) >= 2:
            hidden = readback
        time.sleep(0.04)
    requires(hidden is not None, "the dialog was never hidden by its owner", session.last_snapshot[-2500:])
    # While the owner hides the dialog, input belongs to the parent page again.
    page_dark = False
    deadline = time.monotonic() + 6
    while time.monotonic() < deadline:
        snapshot = session.snapshot()
        if TITLE_A not in snapshot:
            press(session, "切换明暗")
            page_dark = True
            break
        time.sleep(0.04)
    requires(page_dark, "a parent-page control must be operable while the dialog is hidden",
             session.last_snapshot[-2000:])
    _, readback = wait_until(session, lambda snap, rb: "shown;" in rb.trace and TITLE_A in snap,
                             8, "the owner to show the dialog again")
    requires(readback.completed >= 5, "reopening must show the current run", readback.text)
    requires(readback.run == hidden.run and readback.trace.count("start;") == 1,
             "reopening must not start a second run", readback.trace)
    requires("hidden;" in readback.trace and readback.trace.index("hidden;") < readback.trace.index("shown;"),
             readback.trace)
    dialog_requires(session, TITLE_A, f"{readback.completed}/10 完成", CANCEL)
    return ["owner-hides", "run-continues-hidden", "parent-page-takes-input", "reopen-same-run",
            "reopen-keeps-results"]


def case_remount_pending(session):
    """J-06/X-04: unmount/remount while a cancel is pending keeps the owner's lock."""
    press(session, "开始校验（取消后重建）")
    running_past(session, 1)
    dialog_requires(session, TITLE_A, "正在处理", CANCEL)
    press(session, CANCEL)
    _, readback = wait_until(session, lambda snap, rb: "remounted;" in rb.trace and TITLE_A in snap,
                             6, "the owner-driven remount")
    requires(readback.trace.index("unmount;") < readback.trace.index("remounted;"), readback.trace)
    # The remounted instance must be seen still locked while the owner is pending.
    _, waiting = wait_until(
        session,
        lambda snap, rb: "remounted;" in rb.trace and rb.state == "cancelling"
        and any(item["disabled"] for item in session.buttons(CANCELLING)),
        6, "the remounted dialog to show its locked cancel control")
    requires(waiting.trace.count("cancel-requested;") == 1,
             "the remounted instance must not repeat the request", waiting.trace)
    _, readback = wait_until(session, lambda snap, rb: rb.state == "cancelled", 6, "the cancelled state")
    requires(readback.trace.count("cancel-requested;") == 1,
             "the remounted dialog must not repeat the request", readback.trace)
    return ["unmount-remount-pending", "owner-lock-survives-remount", "no-second-request"]


def case_late_reject(session):
    """J-06: a rejection arriving after the task ended cannot revive Cancel."""
    press(session, "开始校验（迟到拒绝）")
    running_past(session, 2)
    press(session, CANCEL)
    _, readback = wait_until(session, lambda snap, rb: "cancel-rejected-late;" in rb.trace, 8,
                             "the task to finish and the late rejection to arrive")
    trace = readback.trace
    requires(trace.index("cancel-held;") < trace.index("finish;") < trace.index("cancel-rejected-late;"),
             trace)
    requires(readback.state == "failed" and readback.completed == 10,
             "the natural terminal state must win", readback.text)
    dialog_requires(session, TITLE_A, "任务失败", CLOSE)
    dialog_lacks(session, TITLE_A, "取消被拒绝", CANCEL)
    return ["natural-finish-wins", "late-rejection-ignored"]


def case_config_error(session):
    """J-05/X-04: an illegal progress snapshot is named once and blocks the action."""
    press(session, "传入非法进度")
    press(session, "开始校验")
    _, readback = wait_until(session, lambda snap, rb: "完成计数应等于成功、失败与跳过之和" in snap, 4,
                             "the named configuration error")
    requires(readback.error_count == 1, "the error must be reported exactly once", readback.text)
    target = control(session, CANCEL)
    requires(target["disabled"], "an illegal snapshot must block Cancel", session.last_snapshot[-2500:])
    time.sleep(0.7)
    readback = Readback(session.snapshot())
    requires(readback.error_count == 1, "an unchanged error must not be reported again", readback.text)
    corrected = "完成计数应等于成功、失败与跳过之和"
    wait_until(session, lambda snap, rb: rb.completed >= 3 and corrected not in session.dialog(TITLE_A),
               6, "the owner to correct the snapshot")
    readback = Readback(session.snapshot())
    dialog_lacks(session, TITLE_A, corrected)
    requires(readback.error_count == 1, "the correction must not report again", readback.text)
    press(session, CANCEL)
    _, readback = wait_until(session, lambda snap, rb: rb.state == "cancelled", 6, "Cancel to work again")
    return ["config-error-named-once", "config-error-blocks-action", "correction-recovers"]


def case_scroll_results(session):
    """J-05: a thousand provided results stay scrollable from first to last item."""
    press(session, "开始千条明细")
    # The native list calibration of a thousand rows occupies the UI thread for
    # a few seconds; poll gently inside the case's own time budget.
    _, readback = wait_until(session, lambda snap, rb: rb.completed == 1000 and rb.state in ("failed", "succeeded"),
                             8.4, "the thousand-record task to finish", interval=0.3)
    dialog_requires(session, TITLE_A, "最近 1000 项结果", "1000/1000 完成", "校验 R01", CLOSE)
    # Whether the provider starts with a windowed list or a full calibration
    # frame is recorded, not assumed; both ends must be readable.
    initially_windowed = "校验 R1000" not in session.dialog(TITLE_A)
    requires(session.scroll_results_to_end(), "the results list could not scroll to its last item",
             session.last_snapshot[-2500:])
    dialog_requires(session, TITLE_A, "校验 R1000")
    session.out_dir.joinpath("results-window.json").write_text(
        json.dumps({"initially_windowed": initially_windowed}), encoding="utf-8")
    return ["thousand-results-first-item", "thousand-results-scrolls-to-last",
            "initially-windowed" if initially_windowed else "initially-full-frame"]


def case_both_instances(session):
    """X-05: two open instances; an action reaches only the top modal's task."""
    press(session, "开始双任务")
    wait_until(session, lambda snap, rb: TITLE_A in snap and TITLE_B in snap
               and rb.discovery_state == "running" and rb.state == "running", 6, "both dialogs")
    press(session, CANCEL, last=True)
    _, readback = wait_until(session, lambda snap, rb: rb.discovery_state == "cancelled", 6,
                             "the discovery task (top modal) to be cancelled")
    requires(readback.discovery_trace.count("cancel-requested;") == 1,
             "the top modal must issue exactly one request", readback.discovery_trace)
    requires("cancel-requested;" not in readback.trace and readback.state == "running",
             "the lower dialog's task must be untouched", readback.text)
    dialog_requires(session, TITLE_B, "已取消", CLOSE)
    press(session, CLOSE)
    wait_until(session, lambda snap, rb: TITLE_B not in snap, 4, "the cancelled dialog to close")
    press(session, CANCEL)
    _, readback = wait_until(session, lambda snap, rb: "cancel-requested;" in rb.trace, 6,
                             "the validation task to receive its own request")
    requires(readback.trace.count("cancel-requested;") == 1, readback.trace)
    return ["two-instances-open", "top-modal-action-isolated", "second-task-own-request"]


def case_cannot_cancel(session):
    """X-03: a task the owner declares non-interruptible explains itself and stays disabled."""
    press(session, "开始不可取消任务")
    wait_until(session, lambda snap, rb: "当前任务不可中断" in snap and rb.state == "running", 6,
               "the non-interruptible notice")
    dialog_requires(session, TITLE_A, "写入系统目录，此步骤由应用声明为不可中断", "当前任务不可中断", CANCEL)
    target = control(session, CANCEL)
    requires(target["disabled"], "Cancel must be disabled for a non-interruptible task",
             session.last_snapshot[-2500:])
    if session.backend == "vue":
        requires(session.dialog_is_active(TITLE_A), "the dialog container must hold focus when nothing is cancellable",
                 session.last_snapshot[-2000:])
        active = [line for line in session.last_snapshot.splitlines() if "[active]" in line]
        session.out_dir.joinpath("focus.txt").write_text(chr(10).join(active), encoding="utf-8")
    else:
        focus = system_focus(session, "not-cancellable")
        # Native has no focusable dialog container: focus stays on the trigger.
        # The contract that can be observed here is that no page control is
        # operable (the system tree reports them disabled) and focus stays in
        # the owned window.
        # Native dialogs have no focusable container widget: the runtime takes
        # the focus off the page, so no control holds the focus flag.
        requires(focus["focused"] == [], "no page or disabled control may hold focus behind the modal", focus)
        page = [row for row in focus["buttons"] if row["name"] != CANCEL]
        requires(page and all(row["enabled"] is False for row in page),
                 "every page control must be disabled behind the modal", focus)
    try:
        # A disabled control may carry no actionable reference at all.
        session.press(target["handle"])
        refused_by_provider = False
    except ExpectedActionFailure:
        refused_by_provider = True
    time.sleep(0.3)
    readback = Readback(session.snapshot())
    requires("cancel-requested;" not in readback.trace and readback.state == "running",
             "a disabled control must not reach the owner", readback.text)
    session.out_dir.joinpath("disabled-press.json").write_text(
        json.dumps({"refused_by_provider": refused_by_provider}), encoding="utf-8")
    session.screenshot("cannot-cancel.png")
    return ["non-interruptible-notice", "cancel-disabled",
            "dialog-container-holds-focus" if session.backend == "vue" else "focus-taken-off-the-page",
            "no-request-from-disabled",
            "disabled-press-refused" if refused_by_provider else "disabled-press-ignored"]


def visual_case(name, dark):
    def body(session):
        """X-03: real screenshots of the same build in both themes at the fixture snapshot."""
        if dark:
            press(session, "切换明暗")
        press(session, "开始校验")
        wait_until(session, lambda snap, rb: at_fixture(session, snap, rb), 8,
                   "the 6/10 fixture snapshot")
        # The detail window is rebuilt on the component's next tick, so the
        # failure detail can trail the counters by one tick on a fast backend.
        wait_until(session, lambda snap, rb: "R06 的值不是非空正整数" in session.dialog(TITLE_A), 2,
                   "the failure detail to join the snapshot")
        dialog_requires(session, TITLE_A, "5 成功、1 失败", "R06 的值不是非空正整数")
        image = session.screenshot(name)
        requires(image.stat().st_size > 2000, "the screenshot is empty")
        return ["fixture-snapshot", f"theme-{'dark' if dark else 'light'}", "real-screenshot"]
    return body


def case_focus(session):
    """Focus: Cancel on open, Tab stays inside the modal, Close takes focus at terminal."""
    press(session, "开始校验")
    running_past(session, 1)
    requires(control(session, CANCEL)["focused"], "Cancel must hold focus when the dialog opens",
             session.last_snapshot[-2000:])
    for _ in range(3):
        session.key("Tab")
        session.snapshot()
        inside = [item for item in session.buttons(CANCEL) if item["focused"]]
        requires(inside, "Tab must keep focus inside the modal", session.last_snapshot[-2000:])
    return ["focus-on-cancel", "tab-trapped-in-modal"]


SYSTEM_READER = r"""
Add-Type -AssemblyName UIAutomationClient
Add-Type -AssemblyName UIAutomationTypes
[Console]::OutputEncoding = [System.Text.UTF8Encoding]::new()
$ErrorActionPreference = 'Stop'
$window = (Get-Content -Raw -LiteralPath (Join-Path $PSScriptRoot 'system-window.txt')) -split ' '
$root = [System.Windows.Automation.AutomationElement]::FromHandle([IntPtr]([long]$window[0]))
if ($root.Current.ProcessId -ne [int]$window[1]) { throw 'system window owner changed' }
$condition = [System.Windows.Automation.PropertyCondition]::new(
    [System.Windows.Automation.AutomationElement]::ControlTypeProperty,
    [System.Windows.Automation.ControlType]::Button)
$nodes = $root.FindAll([System.Windows.Automation.TreeScope]::Descendants, $condition)
$rows = @()
$cancel = $null
foreach ($node in $nodes) {
    $current = $node.Current
    $rect = $current.BoundingRectangle
    $rows += [pscustomobject]@{name=$current.Name; role='ControlType.Button'; enabled=$current.IsEnabled;
        focus=$current.HasKeyboardFocus; offscreen=$current.IsOffscreen;
        x=$rect.X; y=$rect.Y; width=$rect.Width; height=$rect.Height}
    if ($current.Name -eq '取消任务' -and $current.IsEnabled -and -not $current.IsOffscreen -and $null -eq $cancel) {
        $cancel = $node
    }
}
if ($window[2] -eq 'invoke') {
    if ($null -eq $cancel) { $action = 'none: enabled system cancel button missing' }
    else {
        $cancel.GetCurrentPattern([System.Windows.Automation.InvokePattern]::Pattern).Invoke()
        $action = 'InvokePattern.Invoke'
    }
} else {
    $action = 'read-only'
}
[Console]::WriteLine((@{action=$action; window=@{handle=$window[0]; pid=$window[1]}; nodes=$rows} | ConvertTo-Json -Depth 4))
"""


SYSTEM_FOCUS = r"""
Add-Type -AssemblyName UIAutomationClient
Add-Type -AssemblyName UIAutomationTypes
[Console]::OutputEncoding = [System.Text.UTF8Encoding]::new()
$ErrorActionPreference = 'Stop'
$window = (Get-Content -Raw -LiteralPath (Join-Path $PSScriptRoot 'system-window.txt')) -split ' '
$root = [System.Windows.Automation.AutomationElement]::FromHandle([IntPtr]([long]$window[0]))
if ($root.Current.ProcessId -ne [int]$window[1]) { throw 'system window owner changed' }
# The element-level focus flag of the application's own tree: it does not
# depend on the window being the foreground window.
$condition = [System.Windows.Automation.PropertyCondition]::new(
    [System.Windows.Automation.AutomationElement]::ControlTypeProperty,
    [System.Windows.Automation.ControlType]::Button)
$buttons = @()
foreach ($node in $root.FindAll([System.Windows.Automation.TreeScope]::Descendants, $condition)) {
    $buttons += @{name=$node.Current.Name; enabled=$node.Current.IsEnabled; focus=$node.Current.HasKeyboardFocus}
}
$focusedButtons = @()
foreach ($row in $buttons) { if ($row.focus) { $focusedButtons += $row.name } }
[Console]::WriteLine((@{
    focused = $focusedButtons
    buttons = $buttons
} | ConvertTo-Json -Depth 4))
"""


def system_focus(session, label):
    """Where the real keyboard focus is, read from the Windows UIA tree."""
    session.snapshot()
    (session.out_dir / "system-window.txt").write_text(
        f'{session.identity["window"]["handle"]} {session.identity["window"]["pid"]} read', encoding="ascii")
    script = session.out_dir / "system-focus.ps1"
    script.write_text(SYSTEM_FOCUS, encoding="utf-8-sig")
    helper = subprocess.run(
        ["powershell.exe", "-NoProfile", "-STA", "-File", str(script)],
        capture_output=True, timeout=ACTION_LIMIT, creationflags=getattr(subprocess, "CREATE_NO_WINDOW", 0))
    requires(helper.returncode == 0, "Windows UIA focus reader failed",
             helper.stderr.decode("utf-8", "replace")[-1200:])
    evidence = json.loads(helper.stdout.decode("utf-8-sig"))
    (session.out_dir / f"system-focus-{label}.json").write_text(
        json.dumps(evidence, ensure_ascii=False, indent=2), encoding="utf-8")
    return evidence


def page_control(session, label):
    """Press a control of the parent page through the provider."""
    return press(session, label)


def case_system_tree(session):
    """X-07: the real Windows accessibility tree of the owned window drives Cancel."""
    # The slower cadence keeps the task running while the system reader starts.
    press(session, "开始慢速校验")
    wait_until(session, lambda snap, rb: rb.state == "running" and TITLE_A in snap and CANCEL in snap,
               6, "the slow task's dialog")
    session.snapshot()
    requires(session.identity["window"]["title"] == "TaskProgressDialog 任务进度",
             "the owned window is not the example", session.identity)
    (session.out_dir / "system-window.txt").write_text(
        f'{session.identity["window"]["handle"]} {session.identity["window"]["pid"]} invoke',
        encoding="ascii")
    script = session.out_dir / "system-tree.ps1"
    script.write_text(SYSTEM_READER, encoding="utf-8-sig")
    # The native accessibility provider publishes on its own tick; poll it
    # with the same bounded reader until the dialog's control is listed.
    evidence = None
    for attempt in range(8):
        helper = subprocess.run(
            ["powershell.exe", "-NoProfile", "-STA", "-File", str(script)],
            capture_output=True, timeout=ACTION_LIMIT,
            creationflags=getattr(subprocess, "CREATE_NO_WINDOW", 0),
        )
        (session.out_dir / "system-tree.err").write_bytes(helper.stderr)
        requires(helper.returncode == 0, "Windows UIA helper failed",
                 helper.stderr.decode("utf-8", "replace")[-1500:])
        evidence = json.loads(helper.stdout.decode("utf-8-sig"))
        evidence["attempt"] = attempt
        if any(row["name"] == CANCEL and row["enabled"] for row in evidence["nodes"]):
            break
        time.sleep(0.25)
    (session.out_dir / "system-tree.json").write_text(json.dumps(evidence, ensure_ascii=False, indent=2), encoding="utf-8")
    cancels = [row for row in evidence["nodes"] if row["name"] == CANCEL]
    requires(len(cancels) == 1, "the system tree must expose exactly one Cancel", evidence)
    cancel = cancels[0]
    requires(cancel["enabled"] and cancel["focus"] and not cancel["offscreen"], cancel)
    requires(cancel["width"] > 0 and cancel["height"] > 0, cancel)
    requires(evidence["action"] == "InvokePattern.Invoke", evidence["action"])
    _, readback = wait_until(session, lambda snap, rb: rb.state == "cancelled", 6,
                             "the system Invoke to reach the owner")
    requires(readback.trace.count("cancel-requested;") == 1, readback.trace)
    return ["system-role-label-focus-bounds", "system-invoke-reaches-owner"]


def case_negative_control(session):
    """X-06: MCP refuses a missing node and a control under the modal; cleanup still holds."""
    press(session, "开始校验")
    running_past(session, 1)
    session.snapshot()
    underlying = control(session, "切换明暗")
    refused_count = 0
    for handle in ("vnode_999999999", underlying["handle"]):
        try:
            session.press(handle)
        except ExpectedActionFailure:
            refused_count += 1
    requires(refused_count == 2, "both refused actions must return an explicit MCP error",
             session.last_snapshot[-2000:])
    readback = Readback(session.snapshot())
    requires(readback.state == "running" and "cancel-requested;" not in readback.trace,
             "a refused action must not change the task", readback.text)
    return ["missing-node-refused", "underlying-control-blocked-by-modal"]


# ---------------------------------------------------------------------------
# Case registry: name -> body, §6 coverage, evidence layer, backends.
# ---------------------------------------------------------------------------

CASES = {
    "progress-cancel": (case_progress_cancel, "J-01,J-02,J-04 / AC-01,02,04,05", "MCP actions + app readback", "native,vue"),
    "finish-failed": (case_finish_failed, "J-01 / AC-02,04", "MCP keyboard + readback", "native,vue"),
    "cancelling-state": (case_cancelling_state, "§5 任务状态 / AC-02,03", "MCP actions + readback", "native,vue"),
    "reject-cancel": (case_reject_cancel, "J-02 / AC-02,03", "MCP actions + readback", "native,vue"),
    "empty-task": (case_empty_task, "J-01 / AC-02", "MCP actions + readback", "native,vue"),
    "indeterminate": (case_indeterminate, "J-01 / AC-02", "MCP actions + readback", "native,vue"),
    "indeterminate-cancel": (case_indeterminate_cancel, "J-02 / AC-02,04", "MCP actions + readback", "native,vue"),
    "hide-reopen": (case_hide_reopen, "J-03 / AC-03,04", "owner-driven + readback", "native,vue"),
    "remount-pending": (case_remount_pending, "J-06,X-04 / AC-03", "owner-driven + readback", "native,vue"),
    "late-reject": (case_late_reject, "J-06 / AC-02,03", "owner-driven + readback", "native,vue"),
    "config-error": (case_config_error, "J-05,X-04 / AC-02,03", "MCP actions + readback", "native,vue"),
    "scroll-results": (case_scroll_results, "J-05 / AC-02,06", "MCP scroll + readback", "native,vue"),
    "both-instances": (case_both_instances, "X-05 / AC-03,04", "MCP actions + readback", "native,vue"),
    "cannot-cancel": (case_cannot_cancel, "X-03 / AC-02,06", "MCP actions + screenshot", "native,vue"),
    "visual-light": (visual_case("visual-light.png", False), "X-03 / AC-06", "real screenshot", "native,vue"),
    "visual-dark": (visual_case("visual-dark.png", True), "X-03 / AC-06", "real screenshot", "native,vue"),
    "focus": (case_focus, "X-05 / AC-02,04", "MCP keyboard + accessible focus", "vue"),
    "system-tree": (case_system_tree, "X-07 / AC-04,06", "Windows UIA system tree + readback", "native"),
    "negative-control": (case_negative_control, "X-06 / AC-04,06", "MCP refusal + cleanup", "native"),
    "reopen-app": (None, "X-02,X-06 / AC-04,06", "whole-app exit, restart, readback", "native,vue"),
}

SOURCE_FILES = (
    "packages/task-progress/package.at", "packages/task-progress/pac.at",
    "packages/task-progress/task_progress.at", "packages/task-progress/task_progress_model.at",
    "examples/task-progress/pac.at", "examples/task-progress/src/front/app.at",
)


def make_session(args, output, log, journal):
    common = dict(out_dir=output, log=log, journal=journal, startup_timeout=args.startup_timeout)
    if args.backend == "native":
        return NativeTaskSession(args.auto_bin, args.ui_tool_bin, args.app_dir, **common)
    return VueTaskSession(args.ui_tool_bin, args.app_dir, mcp_config=args.browser_mcp_config, **common)


def run_session(args, output, body):
    """Start, exercise, read back and release one application process."""
    output.mkdir(parents=True, exist_ok=True)
    result = {}
    started = time.monotonic()
    with (output / "rpc.ndjson").open("w", encoding="utf-8") as journal, \
            open(output / "application.log", "w", encoding="utf-8") as log:
        try:
            session = make_session(args, output, log, journal)
        except (CheckFailure, AssertionError, OSError, ValueError, subprocess.SubprocessError) as error:
            return {"result": "fail", "error": f"startup failed: {str(error)[:2500]}"}
        try:
            result.update(identity=session.identity, provider=session.provider,
                          startup_seconds=round(time.monotonic() - started, 3))
            actions = time.monotonic()
            result.update(result="pass", steps=body(session),
                          action_seconds=round(time.monotonic() - actions, 3))
        except ExpectedActionFailure as error:
            result.update(result="fail", error=f"unexpected MCP refusal: {error}")
        except (CheckFailure, AssertionError, OSError, ValueError, subprocess.SubprocessError) as error:
            result.update(result="fail", error=str(error)[:3000] or repr(error))
        finally:
            (output / "last-tree.txt").write_text(session.last_snapshot, encoding="utf-8")
            cleanup = time.monotonic()
            try:
                result["cleanup"] = session.release()
            except (CheckFailure, AssertionError, OSError) as error:
                result.update(result="fail", cleanup_error=str(error)[:2000])
            result["cleanup_seconds"] = round(time.monotonic() - cleanup, 3)
            result["elapsed_seconds"] = round(time.monotonic() - started, 3)
    return result


def exit_body(session):
    """First leg: finish a task, close its dialog, leave through the page."""
    press(session, "开始空任务")
    wait_until(session, lambda snap, rb: rb.state == "succeeded", 4, "the empty task to succeed")
    press(session, CLOSE)
    wait_until(session, lambda snap, rb: TITLE_A not in snap, 4, "the dialog to close")
    if hasattr(session, "exit_through_page"):
        session.exit_through_page()
        return ["task-finished-and-closed", "exit-through-page-control"]
    return ["task-finished-and-closed", "provider-stdio-eof"]


def reopened_body(session):
    """Second leg: a new process with fresh state serves the same controls."""
    _, readback = wait_until(session, lambda snap, rb: rb.state is not None, 6,
                             "the restarted application to publish its state")
    requires(readback.state == "idle" and readback.trace == "" and readback.run == "",
             "a restarted application must start from fresh state", session.last_snapshot[-1500:])
    press(session, "开始校验")
    running_past(session, 1)
    return ["fresh-state-after-restart", "new-session-controls-work"]


def run_reopen(args, output):
    first = run_session(args, output / "first", exit_body)
    report = {"first": first, "result": first["result"]}
    if first["result"] != "pass":
        return report
    if "exit" in first.get("cleanup", {}) and first["cleanup"]["exit"] != "page":
        return dict(report, result="fail", error="the first application did not leave through its own exit control")
    again = run_session(args, output / "reopened", reopened_body)
    report.update(reopen=again, result=again["result"])
    if again["result"] == "pass":
        key = "front_pid" if args.backend == "native" else "preview_pid"
        if first["identity"][key] == again["identity"][key]:
            report.update(result="fail", error="restart reused the previous application process")
    return report


def missing_prerequisites(args):
    """A missing capability is not_run, never a silent pass or a fallback."""
    if os.name != "nt":
        return "this gate has only a Windows runner; the platform is recorded as not_run"
    if not Path(args.auto_bin).is_file() or not Path(args.ui_tool_bin).is_file():
        return "prepared auto and auto-ui-tool executables are required"
    if not args.app_dir.is_dir():
        return "the prepared application directory is required"
    if args.backend == "vue":
        if not args.browser_mcp_config or not Path(args.browser_mcp_config).is_file():
            return "a browser MCP provider configuration is required (--browser-mcp-config)"
        if not (args.app_dir / "node_modules" / "vite" / "bin" / "vite.js").is_file():
            return "an installed Vite is required in the prepared Vue project"
        tag_input_preview.RECEIPT = PREVIEW_RECEIPT
        try:
            tag_input_preview.checked_preview(args.app_dir)
        except (OSError, ValueError) as error:
            return f"the prepared Vue preview is not bound to its sources: {error}"
    return None


def source_digests(backend):
    files = [REPOSITORY / name for name in SOURCE_FILES]
    if backend == "vue":
        generated = REPOSITORY / "examples/task-progress/gen/front/vue"
        files += [generated / "src/App.vue", generated / "src/components/TaskProgressDialog.vue",
                  generated / PREVIEW_RECEIPT]
    return {path.relative_to(REPOSITORY).as_posix(): digest(path) for path in files if path.is_file()}


def main():
    parser = argparse.ArgumentParser(description="PLAN-095 TaskProgressDialog product checks")
    parser.add_argument("--auto-bin")
    parser.add_argument("--ui-tool-bin")
    parser.add_argument("--out-dir")
    parser.add_argument("--backend", choices=["native", "vue"])
    parser.add_argument("--case", choices=sorted(CASES), default="progress-cancel")
    parser.add_argument("--app-dir", help="isolated application source (native) or generated Vue project")
    parser.add_argument("--browser-mcp-config", help="browser MCP provider configuration (Vue)")
    parser.add_argument("--startup-timeout", type=float, default=120.0)
    parser.add_argument("--prepare-vue", help="build the development preview bundle and its receipt, then exit")
    args = parser.parse_args()

    if args.prepare_vue:
        tag_input_preview.RECEIPT = PREVIEW_RECEIPT
        sys.argv = ["tag_input_preview", args.prepare_vue]
        tag_input_preview.main()
        return 0

    requires(args.auto_bin and args.ui_tool_bin and args.out_dir and args.backend,
             "--auto-bin, --ui-tool-bin, --out-dir and --backend are required", "")
    args.auto_bin = Path(args.auto_bin).resolve()
    args.ui_tool_bin = Path(args.ui_tool_bin).resolve()
    args.browser_mcp_config = Path(args.browser_mcp_config).resolve() if args.browser_mcp_config else None
    default = REPOSITORY / "examples/task-progress"
    args.app_dir = (Path(args.app_dir).resolve() if args.app_dir else
                    default / "gen/front/vue" if args.backend == "vue" else default)
    out = Path(args.out_dir)
    out.mkdir(parents=True, exist_ok=True)
    system = platform.system().lower()
    report = {
        "plan": PLAN, "revision": REVISION, "platform": system, "backend": args.backend,
        "gate": f"{system}-{args.backend}", "case": args.case, "app_dir": str(args.app_dir),
        "runner_sha256": digest(__file__), "startup_limit_seconds": args.startup_timeout,
        "result": "not_run",
    }
    body, coverage, layer, backends = CASES[args.case]
    report.update(coverage=coverage, layer=layer)
    problem = missing_prerequisites(args)
    if args.backend not in backends.split(","):
        problem = f"this case needs its declared backend ({backends})"
    if problem is None:
        report["tools"] = {"auto": digest(args.auto_bin), "auto_ui_tool": digest(args.ui_tool_bin)}
        if args.browser_mcp_config:
            report["tools"]["browser_mcp_config"] = digest(args.browser_mcp_config)
            report["mcp_provider"] = provider_version(args.browser_mcp_config)
        report["source"] = source_digests(args.backend)
        started = time.monotonic()
        if args.case == "reopen-app":
            report.update(run_reopen(args, out))
        else:
            report.update(run_session(args, out, body))
        report["wall_seconds"] = round(time.monotonic() - started, 3)
        if report["result"] == "pass" and report["wall_seconds"] > 10:
            report.update(result="fail", error="Product case exceeded the 10-second wall-time limit")
        report["artifacts"] = {
            path.relative_to(out).as_posix(): digest(path)
            for path in sorted(out.rglob("*"))
            if path.is_file() and path.name != "report.json"
            and path.suffix in {".png", ".log", ".ndjson", ".txt", ".json", ".err"}
        }
    else:
        report["error"] = problem
    (out / "report.json").write_text(json.dumps(report, ensure_ascii=False, indent=2), encoding="utf-8")
    print(json.dumps({key: report.get(key) for key in
                      ("gate", "case", "result", "wall_seconds", "error", "cleanup_error")}, ensure_ascii=False))
    return {"pass": 0, "fail": 1, "not_run": 2}[report["result"]]


def provider_version(config_path):
    """Name and version of the configured browser MCP provider (no credentials)."""
    try:
        config = json.loads(Path(config_path).read_text(encoding="utf-8-sig"))
        cli = Path(config.get("args", [""])[0])
        package = cli.parent / "package.json"
        if package.is_file():
            manifest = json.loads(package.read_text(encoding="utf-8"))
            return {"name": manifest.get("name"), "version": manifest.get("version"),
                    "args": config.get("args", [])[1:]}
    except (OSError, ValueError, IndexError, KeyError):
        pass
    return {"name": "unknown", "config": Path(config_path).name}



if __name__ == "__main__":
    sys.exit(main())

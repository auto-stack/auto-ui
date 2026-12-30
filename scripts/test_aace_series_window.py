"""Interactive Windows checks for original collection, clock and store demos."""

import argparse
import json
import re
import time
from hashlib import sha256
from pathlib import Path

from test_aace_demo_window import DemoWindow, check, write_json


def calculator(ui):
    ui.verify("Init", mode="basic", display="0")
    ui.key("2", "Key2", expr="2")
    ui.button("+", "Operator", "+")
    ui.button("3", "Digit", 3)
    ui.button("*", "Operator", "*")
    ui.button("4", "Digit", 4)
    ui.button("=", "Equals", display="14", error="")
    ui.capture("result", "14")
    ui.button("Scientific", "SetMode", "scientific", mode="scientific")
    ui.capture("scientific", "sqrt", "sin")
    ui.button("Programmer", "SetMode", "programmer", mode="programmer")
    ui.button("HEX", "PBase", "HEX", pbase="HEX")
    ui.button("A", "PDigit", "A", pnum_lo=10)
    ui.button("+", "POp", "+", pop="+")
    ui.button("F", "PDigit", "F", pnum_lo=15)
    ui.button("=", "PEq", pnum_lo=25, perr="")
    ui.capture("hex", "19", "25")


def weather(ui):
    ui.verify("Init", city_id="beijing", layout_mode="landscape", forecast_tab="hourly")
    ui.button("上海", "SelectCity", "shanghai", city_zh="上海", city_id="shanghai")
    # Check that record expressions use this event's fields, including
    # punctuation and non-ASCII data. The demo compares ASCII id with "上海".
    data = ui.last
    hours, days = data["hourly"], data["daily"]
    check(len(hours) == 8 and len(days) == 5, "incomplete forecast")
    check(all(r["temp"] == data["temp"] and r["icon"] == data["icon"]
              and r["now"] == (i == 0) for i, r in enumerate(hours)), "stale hourly data")
    check(days[0]["cond"] == data["cond_zh"] and days[0]["tmax"] == data["temp"]
          and days[3]["cond"] == "小雨", "stale day data")
    ui.capture("hourly", "上海", "21:00", data["temp"])
    ui.button("5日", "SetForecastTab", "daily", forecast_tab="daily")
    ui.button("竖屏", "SetLayout", "portrait", layout_mode="portrait")
    ui.capture("portrait", "周五", "周四", "🌧️")
    ui.button("刷新", "Refresh", updated_at="14:31", refreshing=False)
    ui.button("哈尔滨", "SelectCity", "harbin", city_zh="哈尔滨")
    ui.button("横屏", "SetLayout", "landscape", layout_mode="landscape")
    ui.button("24小时", "SetForecastTab", "hourly", forecast_tab="hourly")
    ui.capture("landscape", "哈尔滨", "21:00")

class TimerWindow(DemoWindow):
    """Consume real interleaved timer events without masking a missed action."""

    tick = "Tick"

    def verify(self, event, arg=None, **expected):
        while True:
            self.remaining()
            rows = self.trace.read_bytes().split(b"\n")[:-1] if self.trace.exists() else []
            if len(rows) <= len(self.steps):
                time.sleep(0.01)
                continue
            if event == self.tick or json.loads(rows[len(self.steps)])["event"] != self.tick:
                break
            super().verify(self.tick)
        super().verify(event, arg, **expected)

    def check_events(self):
        for line in self.trace.read_bytes().split(b"\n")[len(self.steps):-1]:
            row = json.loads(line)
            check(row["pid"] == self.process.pid and row["event"] == self.tick, "unexpected event")


class NotesWindow(TimerWindow):
    tick = "tag_input_Tick"

    def saved_frame(self):
        # Iced's offscreen dump can omit editor glyphs. Inspect the actual
        # presented window at its default size and the monitor's scale.
        import numpy as np
        from PIL import Image
        from aace_perf_window import Client
        hwnd = self.api.window(self.process.pid)
        check(hwnd and self.api.owns(hwnd, self.process.pid), "missing Notes window")
        w, h = self.api.size(hwnd)
        check(abs(w / h - 1.6) < 0.01, "Notes test requires default desktop size")
        client = Client(self.graphics, hwnd, (w, h))
        try:
            while True:
                self.remaining()
                client.read()
                frame = client.image
                if frame is not None:
                    # Below the tag editor and inside the list, away from dividers.
                    def ink(x, y, right, bottom):
                        region = frame[round(y*h/800):round(bottom*h/800),
                                       round(x*w/1280):round(right*w/1280), 1]
                        return int(np.count_nonzero(region > 110))
                    body = ink(350, 288, 490, 350)
                    rows = ink(40, 320, 230, 520)
                    if body > 20 and rows > 80:
                        break
                time.sleep(0.02)
            check(self.api.owns(hwnd, self.process.pid), "lost Notes window")
            Image.frombytes("RGB", (w, h), frame.tobytes(), "raw", "BGRX").save(
                self.out / "saved-client.png", compress_level=1)
            write_json(self.out / "saved-client.json",
                       dict(pid=self.process.pid, body_pixels=body, list_pixels=rows))
        finally:
            client.close()


def clock(ui):
    ui.verify("Init", tab="clock", interval=250)
    ui.verify("Tick")
    check(ui.last["w_local"] != "--:--:--", "clock did not advance")
    ui.capture("dial", "数字时钟")
    ui.button("世界时钟", "SelectTab", "world", tab="world")
    while not ui.last["w_rows"]:
        ui.verify("Tick")
    check(len(ui.last["w_rows"]) == len(ui.last["cities"]), "incomplete world clock")
    ui.capture("world", "London", "Tokyo")
    ui.button("秒表", "SelectTab", "stopwatch", tab="stopwatch")
    ui.button("开始", "Start", sw_on="true")
    # The MCP adapter emits an extra tick on a button press. Also wait
    # for the periodic subscription without sending another user action.
    for elapsed in (250, 500, 750, 1000):
        ui.verify("Tick")
        check(ui.last["elapsed"] == elapsed, "skipped stopwatch tick")
    ui.button("停止", "Stop", sw_on="false")
    ui.button("复位", "Reset", elapsed=0)
    ui.button("闹钟", "SelectTab", "alarm", tab="alarm")
    ui.button("08:30", "AQuick", [8, 30], a_h=8, a_m=30)
    ui.button("添加", "AAdd", alarm1="08:30")
    ui.button("计时器", "SelectTab", "timer", tab="timer")
    ui.button("5分钟", "TQuick", 300, t_set_m=5, t_set_s=0)
    ui.capture("timer", "25分钟")

def submit(ui, label, event, **expected):
    element = ui.inputs()[label][0]
    ui.call("action", element_id=element, action="submit")
    ui.verify(event, **expected)


def todo(ui):
    ui.verify("Init", todo_list_filter="all")
    label = "What needs to be done?"
    ui.type(label, "本地验证", "SetInput", "todo_store_input")
    submit(ui, label, "AddTodo", todo_store_input="")
    item = ui.last["todo_store_todos"][-1]
    check(item["text"] == "本地验证" and not item["done"], "incorrect new item")
    ui.capture("added", "本地验证")
    tree = ui.snapshot()
    ids = re.findall(r"checkbox #(vnode_\d+)", tree)
    check(len(ids) == 1 + len(ui.last["todo_store_todos"]), "missing checkboxes")
    ui.call("action", element_id=ids[-1], action="toggle")
    ui.verify("todo_list_ToggleTodo", item["id"])
    check(ui.last["todo_store_todos"][-1]["done"], "toggle did not update model")
    ui.button("Active", "todo_list_FilterActive", todo_list_filter="active")
    check("本地验证" not in ui.snapshot(), "completed item in active list")
    ui.button("Completed", "todo_list_FilterCompleted", todo_list_filter="completed")
    ui.capture("completed", "本地验证")
    ui.button("All", "todo_list_FilterAll", todo_list_filter="all")
    ui.button("本地验证", "todo_list_StartEdit", item["id"], todo_store_editing_id=item["id"])
    ids = re.findall(r"input #(vnode_\d+)", ui.snapshot())
    check(len(ids) == 2, "missing edit input")
    ui.call("action", element_id=ids[1], action="type_text", value="已编辑待办")
    ui.verify("todo_list_EditInputChanged", "已编辑待办", todo_store_edit_text="已编辑待办")
    ui.button("✓", "todo_list_CommitEdit", todo_store_todo_error=0)
    ui.capture("edited", "已编辑待办")


def todo_reopened(ui):
    ui.verify("Init", todo_list_filter="all")
    item = ui.last["todo_store_todos"][-1]
    check(item["text"] == "已编辑待办" and item["done"], "saved todo not restored")
    ui.capture("restored", "已编辑待办")


def alarm_reopened(ui):
    ui.verify("Init", alarm1="08:30")
    ui.button("闹钟", "SelectTab", "alarm", tab="alarm")
    ui.capture("alarm", "08:30")



def notes_reopened(ui):
    ui.verify("Init", notes_store_active_folder="all")
    ui.type("Search notes", "AACE", "sidebar_SearchChanged", "notes_store_search")
    rows = ui.last["notes_store_notes"]
    check(len(rows) == 1 and rows[0]["title"] == "AACE 笔记", "saved note unavailable")
    check(rows[0]["body"] == "窗口验证" and rows[0]["tags"] == ["local"], "lost body or tags")
    ui.capture("search", "AACE 笔记", "local", "窗口验证")


def notes(ui):
    ui.verify("Init", notes_store_active_folder="all")
    buttons = re.findall(r'button #(vnode_\d+) "[^"]*"(?:(?!button #).)*?"New note"',
                         ui.snapshot(), re.S)
    check(len(buttons) == 1, "missing New note action")
    ui.call("action", element_id=buttons[0], action="press")
    ui.verify("NewNote", notes_store_draft_title="")
    ui.type("Untitled", "AACE 笔记", "editor_EditTitle", "notes_store_draft_title")
    textarea = ui.inputs()["Start writing..."][0]
    ui.call("action", element_id=textarea, action="type_text", value="窗口验证")
    ui.verify("editor_EditBody", "窗口验证", notes_store_draft_body="窗口验证", notes_store_dirty=True)
    submit(ui, "Untitled", "editor_SaveDraft", notes_store_dirty=False)
    ui.type("添加标签", "local", "tag_input_Edit", "tag_input_draft")
    submit(ui, "添加标签", "tag_input_Commit")
    while ui.last["tag_input_phase"] == "pending":
        ui.verify(ui.tick)
    check(ui.last["notes_store_draft_tags"] == ["local"], "tag not committed")
    ui.capture("saved", "AACE 笔记", "窗口验证", "local")
    ui.saved_frame()
    ui.type("Search notes", "no-match-zzz", "sidebar_SearchChanged", "notes_store_search")
    check(not ui.last["notes_store_notes"], "search did not clear results")

RESTART = {"012": alarm_reopened, "013": todo_reopened, "015": notes_reopened}
DEMOS = {"011": calculator, "012": clock, "013": todo, "014": weather, "015": notes}


def main():
    parser = argparse.ArgumentParser(description=__doc__)
    parser.add_argument("--exe", type=Path, required=True)
    parser.add_argument("--out", type=Path, required=True)
    parser.add_argument("--demo", choices=DEMOS, required=True)
    parser.add_argument("--timeout", type=float, default=8)
    args = parser.parse_args()
    if not 0 < args.timeout <= 8:
        parser.error("timeout must be in (0, 8] seconds")
    exe = args.exe.resolve(strict=True)
    out = args.out.resolve()
    digest = sha256(exe.read_bytes()).hexdigest()
    window = {"012": TimerWindow, "015": NotesWindow}.get(args.demo, DemoWindow)
    if args.demo == "015":
        import ctypes
        from aace_perf_window import Graphics, Win32
        api = Win32()
        old = api.dpi_context(ctypes.c_void_p(-4))
        graphics = Graphics()
        ui = window(exe, out, args.timeout)
        ui.api, ui.graphics = api, graphics
        try:
            report = ui.run(notes)
        finally:
            graphics.close()
            if old:
                api.dpi_context(old)
    else:
        report = window(exe, out, args.timeout).run(DEMOS[args.demo])
    if report["passed"] and args.demo in RESTART:
        # Same isolated profile, a new process, new port, PID and event file.
        check((out / "profile.json").is_file(), "no saved profile")
        second = window(exe, out / "reopened", args.timeout)
        second.profile = out / "profile.json"
        again = second.run(RESTART[args.demo])
        write_json(second.out / "report.json", again)
        report["reopened"] = again
        if not again["passed"]:
            report.update(passed=False, error="reopen " + again["error"])
    report.update(executable=str(exe), sha256=digest, demo=args.demo)
    write_json(out / "report.json", report)
    print(args.demo, report["elapsed_ms"], report.get("error", "OK"), flush=True)
    return int(not report["passed"])


if __name__ == "__main__":
    raise SystemExit(main())

"""Drive a freshly linked AutoCalc via its local MCP port and trace.

Run explicitly with --exe <out/bin/auto-calc.exe> --out <new folder>.
Each scenario owns one process, profile, port and deadline. No OS-level
pointer/keyboard input or connection to an already running app is used.
"""

import argparse
from hashlib import sha256
import http.client
import json
import os
from pathlib import Path
import re
import socket
import subprocess
import time


def write_json(path, obj):
    path.write_text(json.dumps(obj, ensure_ascii=False, indent=2) + "\n", encoding="utf-8")


def check(ok, message):
    if not ok:
        raise AssertionError(message)


class Window:
    def __init__(self, exe, out, timeout):
        self.exe = exe
        self.out = out
        self.trace = out / "events.jsonl"
        self.started = time.monotonic()
        self.deadline = self.started + timeout
        self.steps = []
        self.request_id = 0
        self.last = {}
        with socket.socket() as sock:
            sock.bind(("127.0.0.1", 0))
            self.port = sock.getsockname()[1]

    def remaining(self):
        left = self.deadline - time.monotonic()
        if left <= 0:
            raise TimeoutError(f"deadline after {len(self.steps)} events")
        if self.process.poll() is not None:
            raise RuntimeError(f"window exited with {self.process.returncode}")
        return left

    def call(self, method, **params):
        self.request_id += 1
        req = dict(jsonrpc="2.0", id=self.request_id, method="tools/call",
                   params=dict(name="autoui_" + method, arguments=params))
        conn = http.client.HTTPConnection("127.0.0.1", self.port, timeout=min(12, self.remaining()))
        try:
            conn.request("POST", "/mcp", json.dumps(req), {"Content-Type": "application/json"})
            response = conn.getresponse()
            check(response.status == 200, f"{method} HTTP {response.status}")
            reply = json.loads(response.read())
        finally:
            conn.close()
        check("error" not in reply, str(reply.get("error")))
        result = reply["result"]
        message = result["content"][0]["text"]
        check(not result.get("isError"), f"{method} failed: {message}")
        return message

    def rendered(self, expected):
        """Synchronize with the published VTree instead of trusting an early press reply."""
        while True:
            try:
                report = self.call("state", fields=list(expected))
            except ConnectionRefusedError:
                if self.steps:
                    raise
            else:
                fields = dict(re.findall(r"(?m)^\s+(\w+): (.*?) \(\w+\)\s*$", report))
                if all(fields.get(name) == json.dumps(value, ensure_ascii=False)
                       for name, value in expected.items()):
                    return
                (self.out / "last-state.txt").write_text(report, encoding="utf-8")
            time.sleep(min(0.04, self.remaining()))

    def verify(self, event, arg=None, **expected):
        index = len(self.steps)
        while True:
            self.remaining()
            if self.trace.is_file():
                rows = self.trace.read_bytes().split(b"\n")[:-1]
                if len(rows) > index:
                    break
            time.sleep(0.02)
        row = json.loads(rows[index])
        check(row["pid"] == self.process.pid, "foreign trace row")
        check((row["event"], row["arg"]) == (event, arg),
              f"expected {event}({arg!r}), got {row['event']}({row['arg']!r})")
        state = row["state"]
        check(len(state) == 53 and (not self.last or state.keys() == self.last.keys()),
              "incomplete state")
        for name, value in expected.items():
            check(state[name] == value, f"{event} {name}={state[name]!r}, expected {value!r}")
        # In addition to explicit assertions synchronize changed scalar fields.
        # Long history strings use escaped separators in the human MCP formatter.
        fields = {k: v for k, v in state.items() if v != self.last.get(k)
                  and k != "hist_data" and (not isinstance(v, str) or (len(v) < 150 and v.isascii()))}
        self.rendered({**fields, **expected})
        self.last = state
        self.steps.append(dict(event=event, arg=arg, checked=expected,
                               elapsed_ms=round((time.monotonic() - self.started) * 1000)))

    def button(self, label, event, arg=None, **expected):
        self.call("press_sequence", keys=[label], delay_ms=0)
        self.verify(event, arg, **expected)

    def key(self, key, event, modifiers=(), **expected):
        self.call("keyboard", key=key, modifiers=list(modifiers))
        self.verify(event, **expected)

    def type(self, placeholder, value, event, field):
        reply = self.call("find", kind="input", label=placeholder)
        ids = re.findall(r"(?i)\binput\s+(vnode_\d+)", reply)
        check(len(ids) == 1, f"expected one input for {placeholder!r}: {reply}")
        self.call("action", element_id=ids[0], action="type_text", value=value)
        self.verify(event, value, **{field: value})

    def capture(self, name, *labels):
        snapshot = self.call("snapshot", mode="rendered")
        (self.out / (name + ".txt")).write_text(snapshot, encoding="utf-8")
        for label in labels:
            check(label in snapshot, f"{label!r} missing from {name} snapshot")
        self.call("screenshot", name=name, baseline=True)
        path = self.out / "tests/screenshots" / (name + ".png")
        image = path.read_bytes()
        check(image.startswith(b"\x89PNG\r\n\x1a\n") and len(image) > 1024, "missing screenshot")
        return sha256(image).hexdigest()

    def run(self, scenario):
        self.out.mkdir()
        env = dict(os.environ, AUTOUI_MCP_PORT=str(self.port),
                   AUTOUI_AACE_TRACE=str(self.trace),
                   AUTOUI_AACE_GRID_TRACE=str(self.out / "grid.jsonl"),
                   AUTO_VM_STORAGE_FILE=str(self.out / "profile.json"))
        with (self.out / "process.log").open("wb") as log:
            self.process = subprocess.Popen([self.exe], env=env, cwd=self.out, stdout=log,
                                            stderr=subprocess.STDOUT, stdin=subprocess.DEVNULL)
        report = dict(scenario=scenario.__name__, pid=self.process.pid, steps=self.steps, passed=False)
        try:
            self.verify("Init", display="0", mode="basic", dark_mode=True)
            scenario(self)
            check(len(self.trace.read_bytes().splitlines()) == len(self.steps), "unexpected event")
            report["passed"] = True
        except Exception as exc:
            report["error"] = f"{type(exc).__name__}: {exc}"
        finally:
            if self.process.poll() is None:
                self.process.terminate()
                try:
                    self.process.wait(timeout=3)
                except subprocess.TimeoutExpired:
                    self.process.kill()
                    self.process.wait(timeout=3)
            report["elapsed_ms"] = round((time.monotonic() - self.started) * 1000)
            write_json(self.out / "report.json", report)
        return report


def basic(ui):
    ui.button("2", "Digit", 2, display="2")
    ui.button("+", "Operator", "+")
    ui.key("3", "Key3")
    ui.key("Enter", "Equals", display="5", error="")
    ui.button("MS", "MemSave", mem_set=True, mem_val="5")
    ui.button("C", "Clear", display="0")
    ui.button("MR", "MemRecall", display="5")
    ui.capture("basic", "Basic", "5")


def scientific(ui):
    ui.button("Scientific", "SetMode", "scientific", mode="scientific")
    ui.button("√x", "SciFn", "sqrt")
    ui.button("8", "Digit", 8)
    ui.button("1", "Digit", 1)
    ui.button(")", "Paren", ")")
    ui.button("=", "Equals", display="9", error="")
    ui.capture("scientific", "Scientific", "9")


def programmer(ui):
    ui.button("Programmer", "SetMode", "programmer", mode="programmer")
    ui.button("Expr", "PToggleExpr", pexpr_open=True)
    ui.type("1 << 16", "0xFF & 0b1111", "PExprChanged", "pexpr_buf")
    ui.button("Eval", "PExprEval", pacc_lo=15, perr="")
    ui.button("DWORD", "PCycleWord", pword="WORD", pacc_lo=15)
    ui.button("Bit Grid", "PToggleBitView", pbit_view=True)
    ui.capture("programmer", "WORD", "Keypad")


def settings(ui):
    ui.button("⚙", "ToggleSettings", show_settings=True)
    dark = ui.capture("dark", "Dark", "English")
    ui.button("Dark", "ToggleTheme", dark_mode=False)
    light = ui.capture("light", "Light", "English")
    check(dark != light, "identical dark and light screenshots")
    ui.button("34D", "CyclePrec", prec=50)
    ui.button("English", "ToggleLang", lang="zh")
    ui.capture("language", "标准", "中文", "50D")
    profile = json.loads((ui.out / "profile.json").read_bytes())
    check((profile["calc_theme"], profile["calc_prec"], profile["calc_lang"]) ==
          ("light", "50", "zh"), "settings not persisted")


def history(ui):
    ui.button("Paste", "TogglePaste", show_paste=True)
    ui.type("Paste expr", "0.1+0.2", "PasteChanged", "paste_buf")
    ui.button("Eval", "PasteEval", display="0.3", error="")
    ui.key("h", "ToggleHistory", modifiers=["Ctrl"], show_history=True)
    ui.type("Note...", "decimal", "HistNoteChanged", "note_buf")
    ui.button("Tag", "HistTagSlot", note_buf="")
    check("decimal" in ui.last["hist_data"], "note not stored")
    ui.type("Search history", "decimal", "HistQueryChanged", "hist_query")
    ui.capture("history", "decimal", "0.3")


def word64(ui):
    ui.button("Programmer", "SetMode", "programmer", mode="programmer")
    for old, new in [("DWORD", "WORD"), ("WORD", "BYTE"), ("BYTE", "QWORD")]:
        ui.button(old, "PCycleWord", pword=new)
    ui.button("Expr", "PToggleExpr", pexpr_open=True)
    ui.type("1 << 16", "0xFFFFFFFF*0xFFFFFFFF", "PExprChanged", "pexpr_buf")
    ui.button("Eval", "PExprEval", pacc="65535:65534:0:1", perr="")
    ui.capture("word64", "QWORD")


def paste(ui, text, expected):
    if not ui.last.get("show_paste"):
        ui.button("Paste", "TogglePaste", show_paste=True)
    ui.type("Paste expr", text, "PasteChanged", "paste_buf")
    ui.button("Eval", "PasteEval", display=expected, error="")


def limits(ui):
    ui.button("Paste", "TogglePaste", show_paste=True)
    for expr in ("2147483648!", "1e200000!"):
        ui.type("Paste expr", expr, "PasteChanged", "paste_buf")
        ui.button("Eval", "PasteEval", error="Overflow", display="0", hist_data="")
    paste(ui, "7*8", "56")
    ui.capture("limits", "56")


def precedence(ui):
    paste(ui, "2+3*4", "14")
    paste(ui, "(2+3)*4", "20")
    paste(ui, "9007199254740993+7", "9007199254741000")
    ui.capture("precedence", "Basic")


def precision(ui):
    ui.button("⚙", "ToggleSettings", show_settings=True)
    ui.button("34D", "CyclePrec", prec=50)
    ui.button("⚙", "ToggleSettings", show_settings=False)
    paste(ui, "1/3", "0." + "3" * 50)
    ui.capture("precision", "Basic")


def recovery(ui):
    ui.button("Paste", "TogglePaste", show_paste=True)
    ui.type("Paste expr", "1/0", "PasteChanged", "paste_buf")
    ui.button("Eval", "PasteEval", error="Cannot divide by zero")
    check(ui.last["hist_data"] == "", "error entered history")
    paste(ui, "6/2", "3")
    ui.capture("recovery", "3")


SCENARIOS = {fn.__name__: fn for fn in (basic, scientific, programmer, settings, history,
                                        precedence, precision, recovery, word64, limits)}


def main():
    parser = argparse.ArgumentParser(description=__doc__)
    parser.add_argument("--exe", type=Path, required=True)
    parser.add_argument("--out", type=Path, required=True)
    parser.add_argument("--scenario", choices=list(SCENARIOS), required=True)
    parser.add_argument("--timeout", type=float, default=8, help="seconds per scenario")
    options = parser.parse_args()
    exe = options.exe.resolve(strict=True)
    out = options.out.resolve()
    if options.timeout <= 0:
        parser.error("timeout must be positive")
    out.mkdir(parents=True)
    summary = dict(executable=str(exe), sha256=sha256(exe.read_bytes()).hexdigest(), runs=[])
    name = options.scenario
    report = Window(exe, out / name, options.timeout).run(SCENARIOS[name])
    summary["runs"].append(report)
    write_json(out / "report.json", summary)
    print(name, report["elapsed_ms"], report.get("error", "OK"), flush=True)
    return int(not report["passed"])


if __name__ == "__main__":
    raise SystemExit(main())

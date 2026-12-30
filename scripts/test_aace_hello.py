"""Windows AAV UI integration tests. The independent age-dispatch test uses the M8 SDK."""
import argparse
from hashlib import sha256
import json
import os
import re
from pathlib import Path
import subprocess
import sys
import time
import unittest

UI = Path(__file__).resolve().parents[1]
MIN = UI / "examples/ui/ace-hello-minimal/src/front"
DEMO = UI / "examples/ui/001-helloworld/src/front/app.at"
COUNTER = UI / "examples/ui/002-counter/src/front/app.at"
NODE = UI / "examples/ui/ace-node-counter/src/front/app.at"
CONFIG = None


def theme_dependency(directory):
    package = UI / "packages/themes"
    try:
        path = Path(os.path.relpath(package, directory))
    except ValueError:
        path = package  # Drive roots differ on Windows.
    (directory / "pac.at").write_text(
        'name: "theme-probe"\nversion: "0.1.0"\n'
        f'dep themes {{ path: {json.dumps(path.as_posix(), ensure_ascii=False)} }}\n',
        encoding="utf-8")


def text_values(node):
    if node["kind"] == "text":
        yield node["text"]
    for child in node.get("children", []):
        yield from text_values(child)


@unittest.skipIf(sys.platform != "win32", "Windows AAV UI and M8 SDK")
class Hello(unittest.TestCase):
    def setUp(self):
        if CONFIG is None:
            self.skipTest("run this file directly with explicit tool paths")
        self.t0 = time.monotonic()
        self.case = CONFIG.out / self._testMethodName
        self.case.mkdir(parents=True)

    def tearDown(self):
        print(f"{self._testMethodName}: {time.monotonic() - self.t0:.3f} s", flush=True)

    def invoke(self, source, expected=None, *, model=None, reject=None, window=False, missing=False):
        if isinstance(source, str):
            raw = self.case / "probe.at"
            raw.write_bytes(source.encode("utf-8"))
            source = raw
        before = source.read_bytes()
        out = self.case / "result"
        vm = self.case / "missing-aav.exe" if missing else CONFIG.aav
        cmd = [sys.executable, "-B", UI / "scripts/aace_hello.py", "--source", source,
               "--lang", CONFIG.lang, "--aav", vm, "--out", out]
        if window or reject:
            cmd += ["--host", CONFIG.host, "--hold-ms", "500"]
        else:
            cmd.append("--no-window")
        p = subprocess.run(cmd, cwd=self.case, capture_output=True, timeout=40,
                           env=dict(os.environ, PYTHONIOENCODING="utf-8"))
        (self.case / "stderr.txt").write_bytes(p.stderr)
        self.assertEqual(source.read_bytes(), before)
        self.assertEqual(list(out.rglob("*.at")), [], "bridge wrote an Auto source")
        receipt = json.loads((out / "run.json").read_bytes())
        if reject:
            self.assertEqual(p.returncode, 1, p.stderr)
            self.assertFalse(receipt["ok"])
            self.assertIn(reject, receipt["error"])
            self.assertIn(reject, p.stderr.decode("utf-8"))
            for name in ("launched.json", "view.json", "window.json"):
                self.assertFalse((out / name).exists(), name)
            return
        self.assertEqual(p.returncode, 0, p.stderr)
        self.assertTrue(receipt["ok"])
        self.assertEqual(receipt["argv"], [str(vm), source.as_posix(), "--live"])
        self.assertEqual(receipt["source_sha256"], sha256(before).hexdigest())
        self.assertEqual(receipt["aav_sha256"], sha256(vm.read_bytes()).hexdigest())
        self.assertEqual(receipt["events"], [])
        self.assertEqual(receipt["frames"], 1)
        self.assertEqual(receipt["window"], window)
        stream = (out / "aav.stdout").read_text(encoding="utf-8")
        ast, marker, payload = stream.partition("\nEND_AST\n")
        self.assertTrue(marker)
        self.assertEqual(ast + "\n", (out / "generated-ast.txt").read_text(encoding="utf-8"))
        self.assertTrue(payload.startswith("BEGIN\t0\n"))
        self.assertIn(f"\nTEXT\t{expected}\n", payload)
        frame = json.loads((out / "view.json").read_bytes())
        self.assertEqual(json.loads(p.stdout), frame)
        self.assertEqual(frame["seq"], 0)
        self.assertEqual(list(text_values(frame["view"])), [expected])
        records = (out / "frames.jsonl").read_bytes().splitlines()
        self.assertEqual(list(map(json.loads, records)),
                         [dict(frame, model=model or {}, event=None, texts=[expected])])
        if window:
            actual = json.loads((out / "window.json").read_bytes())
            self.assertGreater(actual["frames"], 0)
            self.assertEqual(actual["errors"], [])
            self.assertEqual({key: actual[key] for key in frame}, frame)
        else:
            self.assertFalse((out / "launched.json").exists())
        return frame

    def test_hello(self):
        self.invoke(MIN / "app.at", "Hello", window=True)

    def test_body(self):
        self.invoke(MIN / "app-body.at", "你好 Auto", window=True)

    def test_original(self):
        frame = self.invoke(DEMO, "Hello, World!", window=True,
                            model=dict(theme_name="Auto", dark_mode=False))
        self.assertEqual(frame, {
            "seq": 0, "theme": "Auto", "dark": False, "bindings": {},
            "view": {"kind": "col", "style": "p-8 items-center bg-background text-foreground",
                     "children": [{"kind": "text", "text": "Hello, World!", "selectable": True,
                                   "style": "text-4xl font-bold text-primary"}]},
        })

    def test_theme(self):
        theme_dependency(self.case)
        source = DEMO.read_text(encoding="utf-8").replace('"Auto"', '"Solarized"')
        frame = self.invoke(source.replace("= false", "= true"), "Hello, World!",
                            model=dict(theme_name="Solarized", dark_mode=True))
        self.assertTrue(frame["dark"])
        self.assertEqual(frame["theme"], "Solarized")

    def test_computed_text(self):
        self.invoke('fn label(n int) str {\n'
                    '    if n == 42 { return "ok | 42" }\n    return "wrong"\n}\n'
                    'node Demo { view { text label(6 * 7) {} } }', "ok | 42")

    def replay(self, source, events, expected):
        # A separate VM session uses the event names obtained from the first
        # rendered frame. No OS input injection or window clicks in this check.
        before = source.read_bytes()
        commands = "".join(f"{i}\t{event}\n" for i, event in enumerate(events, 1))
        (self.case / "events.stdin").write_bytes(commands.encode("utf-8"))
        p = subprocess.run([CONFIG.aav, source.as_posix(), "--live"], cwd=self.case,
                           input=commands.encode("utf-8"), capture_output=True, timeout=20)
        (self.case / "events.stdout").write_bytes(p.stdout)
        (self.case / "events.stderr").write_bytes(p.stderr)
        self.assertEqual(source.read_bytes(), before)
        self.assertEqual(p.returncode, 0, p.stderr)
        _, marker, payload = p.stdout.decode("utf-8").replace("\r\n", "\n").partition("\nEND_AST\n")
        self.assertTrue(marker)
        chunks = payload.split("\nEND\n")
        self.assertEqual(chunks.pop(), "")
        self.assertEqual(len(chunks), len(events) + 1)
        self.assertEqual(len(chunks), len(expected))
        for seq, (chunk, rows) in enumerate(zip(chunks, expected)):
            head, *body = chunk.splitlines()
            self.assertEqual(head, f"BEGIN\t{seq}")
            self.assertCountEqual(body, rows, f"frame {seq}")

    def test_node_counter(self):
        frame = self.invoke(NODE, "Counter", model={"count": 0}, window=True)
        _, row = frame["view"]["children"]
        self.assertEqual(row["kind"], "row")
        self.assertEqual([(b["text"], b["event"]) for b in row["children"]],
                         [("-", "Dec"), ("Reset", "Reset"), ("+", "Inc")])
        dec, reset, inc = [b["event"] for b in row["children"]]
        self.replay(NODE, [inc, inc, dec, reset],
                    [[f"FIELD\tcount\tint\t{n}", "TEXT\tCounter"] for n in [0, 1, 2, 1, 0]])

    def test_original_counter(self):
        frame = self.invoke(COUNTER, "Counter: 0", window=True,
                            model=dict(count=0, theme_name="Auto", dark_mode=False))
        self.assertEqual(frame["bindings"], {"ArrowUp": "Inc", "ArrowDown": "Dec", "Home": "Reset"})
        col = frame["view"]
        self.assertEqual((col["kind"], col["style"]), ("col", "items-center gap-4 p-6"))
        _, row, palette = col["children"]
        self.assertEqual((row["kind"], palette["kind"]), ("row", "row"))
        self.assertEqual([b["text"] for b in row["children"]], ["-", "Reset", "+"])
        dec, reset, inc = [b["event"] for b in row["children"]]
        self.assertEqual(len({dec, reset, inc}), 3)
        source = json.loads((self.case / "result/source.json").read_bytes())
        raw = COUNTER.read_bytes()
        for tag, statement in [(dec, b".count -= 1"), (reset, b".count = 0"), (inc, b".count += 1")]:
            self.assertRegex(tag, r"^inline_\d+$")
            lo, hi = source["inline"][tag]
            self.assertEqual(raw[lo:hi], statement)
        self.assertEqual([(b["text"], b["event"]) for b in palette["children"]],
                         [("Auto", "UseAuto"), ("Solarized", "UseSolarized"), ("切换明暗", "ToggleMode")])
        self.assertIn("bg-secondary", palette["children"][1]["style"])
        auto, solar, toggle = [b["event"] for b in palette["children"]]
        keys = frame["bindings"]
        events = [inc, keys["ArrowUp"], dec, keys["ArrowDown"], inc, reset,
                  dec, keys["Home"], solar, toggle, auto, toggle]
        states = [(n, "Auto", False) for n in [0, 1, 2, 1, 0, 1, 0, -1, 0]]
        states += [(0, "Solarized", False), (0, "Solarized", True),
                   (0, "Auto", True), (0, "Auto", False)]
        self.replay(COUNTER, events, [
            [f"FIELD\tcount\tint\t{n}", f"FIELD\ttheme_name\tstr\t{theme}",
             f"FIELD\tdark_mode\tbool\t{str(dark).lower()}", f"TEXT\tCounter: {n}"]
            for n, theme, dark in states
        ])

    def test_session_transaction(self):
        # Vary the actual source in a scratch file, including the identifier,
        # initial value, increment and UTF-8 template. The original is read-only.
        theme_dependency(self.case)
        raw = (COUNTER.read_bytes().replace(b"count", b"total")
               .replace(b"total int = 0", b"total int = 7")
               .replace(b" += 1", b" += 3").replace(b"Counter: ", "合计 ".encode()))
        sample = self.case / "variant.at"
        for fault, expected in [(False, [7, 10, 9]), (True, [7, 6])]:
            data = raw
            if fault:
                data = raw.replace(b".Inc -> { .total += 3 }",
                                   b".Inc -> { .total += 3\n .missing = 1 }")
                self.assertNotEqual(raw, data)
            sample.write_bytes(data)
            result = subprocess.run([CONFIG.aav, sample, "--live"], cwd=self.case,
                                    input=b"1\tInc\n1\tInc\n2\tbogus\n3\tDec\nQUIT\n",
                                    capture_output=True, check=True, timeout=5)
            self.assertEqual(sample.read_bytes(), data)
            payload = result.stdout.decode().split("END_AST\n", 1)[1]
            (self.case / f"fault-{fault}.txt").write_bytes(result.stdout)
            self.assertEqual(re.findall(r"^TEXT\t(.+)$", payload, re.M),
                             [f"合计 {n}" for n in expected])
            self.assertEqual(re.findall(r"^FIELD\ttotal\tint\t(-?\d+)$", payload, re.M),
                             list(map(str, expected)))
            self.assertIn("ERROR\t2\tinvalid sequence", payload)
            self.assertIn("ERROR\t2\trejected event", payload)
            self.assertEqual("ERROR\t1\trejected event" in payload, fault)

    def test_separate_aav_event_dispatch(self):
        # Keep the SDK's two-instance checked event regression independent.
        from aace_ui import parse_component

        source = MIN / "app-a2r.at"
        tree = parse_component(source, CONFIG.profiles, self.case)
        rows = list(tree.walk())
        field, = [i for i, n in enumerate(rows) if n.kind == "age-model-field"]
        handler, = [i for i, n in enumerate(rows) if n.kind == "age-on-member"]
        self.assertEqual(rows[field].one(role="field").text(), "count")
        # Single-cell fixture. core_globals.at::global_definition uses the
        # source row and initializer_mode() = 3. AAV takes the name, not index.
        init = 3 * len(rows) + 3 * field + 2
        report = self.case / "events.txt"
        env = dict(os.environ, AAC1047_PROJECT=self.case.as_posix(), AAC1047_PACKAGE="app",
                   AAC1047_INVENTORY="author", AAC1047_TYPED="1", AAC1047_HIR="events",
                   AAC1047_OUTPUT=report.as_posix(), AAC1047_SYS_TARGET="Windows",
                   AAC1047_STEPS="200000000", A2X_RT_BUDGET="2199023255552",
                   AAC1450_COMPONENT="HelloA2r", AAC1450_INSTANCE="hello-0")
        tools = CONFIG.sdk / "bin"
        subprocess.run([tools / "aac1053-compile.exe"], cwd=self.case, env=env,
                       capture_output=True, check=True, timeout=4)
        s = report.read_text(encoding="utf-8")
        self.assertIn(f"EVENT-HANDLER\tHelloA2r\tInc\t{handler}\t", s)
        self.assertIn("G|global count#0 int mut", s)
        blob = re.search(r"^ABC\|([0-9a-f]+)$", s, re.M)
        self.assertIsNotNone(blob)
        abc = self.case / "counter.abc"
        abc.write_bytes(bytes.fromhex(blob[1]))
        self.assertIn(f"HIR|MIR aac.base-mir/1 {abc.stat().st_size}\n|-1|-1", s)
        events = (f"init=d{init};cells=0;ev=0:d{handler};ev=0:d{handler};ev=1:d{handler};"
                  f"ev=0:d{handler}:12;ev=2:d{handler};ev=1:bogus")
        p = subprocess.run([tools / "aav.exe", "age-dispatch", abc, "2", events],
                           cwd=self.case, capture_output=True, check=True, timeout=4)
        (self.case / "dispatch.txt").write_bytes(p.stdout)
        out = dict(line.split("=", 1) for line in p.stdout.decode().splitlines())
        for key, expected in {"STATUS": "OK", "DISPATCHED": "3", "REJECTED": "3",
                              "INST_0": "i32:2", "INST_1": "i32:1", "LIVE_ALLOCS": "0"}.items():
            self.assertEqual(out[key], expected, key)

    def test_missing_vm(self):
        self.invoke(MIN / "app.at", reject="missing-aav.exe", missing=True)

    def test_no_dropped_events(self):
        self.invoke(MIN / "app-a2r.at", reject="unsupported handler")

    def test_no_dropped_sibling(self):
        self.invoke('node App { view {\n text "a" {}\n text "b" {}\n} }',
                    reject="expected one age-view-item")

    def test_unknown_property(self):
        theme_dependency(self.case)
        source = DEMO.read_text(encoding="utf-8").replace("selectable: true", "unexpected: true")
        self.invoke(source, reject="unsupported text property")

    def test_undeclared_theme(self):
        theme_dependency(self.case)
        source = DEMO.read_text(encoding="utf-8").replace('"Auto"', '"Absent"')
        self.invoke(source, reject="undeclared theme")

    def test_missing_theme_dependency(self):
        (self.case / "pac.at").write_text('name: "missing-dep"\n', encoding="utf-8")
        self.invoke(DEMO.read_text(encoding="utf-8"), reject="requires a pac.at theme dependency")

    def test_bad_parse(self):
        self.invoke('node App { view { text "missing } }', reject="parser diagnostics")

    def test_type_check(self):
        self.invoke("node App { view { text 43 {} } }", reject="source.type-mismatch")


if __name__ == "__main__":
    parser = argparse.ArgumentParser(description=__doc__)
    parser.add_argument("--lang", type=lambda s: Path(s).resolve(), default=UI.parent / "auto-lang")
    for flag in ("aav", "sdk", "profiles", "host", "out"):
        parser.add_argument("--" + flag, type=lambda s: Path(s).resolve(), required=True)
    CONFIG, names = parser.parse_known_args()
    sys.path.insert(0, str(CONFIG.lang / "scripts"))
    unittest.main(argv=[sys.argv[0], *names])

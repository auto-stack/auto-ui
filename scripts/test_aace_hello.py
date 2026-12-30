"""Windows integration tests. Supply the same four tool paths as aace_hello.py."""
import argparse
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
CONFIG = None


@unittest.skipIf(sys.platform != "win32", "Windows M8 SDK")
class Hello(unittest.TestCase):
    def setUp(self):
        if CONFIG is None:
            self.skipTest("run this file directly with explicit tool paths")
        self.t0 = time.monotonic()
        self.case = CONFIG.out / self._testMethodName
        self.case.mkdir(parents=True)

    def tearDown(self):
        print(f"{self._testMethodName}: {time.monotonic() - self.t0:.3f} s", flush=True)

    def invoke(self, source, expected=None, *, reject=None, window=False, missing=False):
        if isinstance(source, str):
            raw = self.case / "probe.at"
            raw.write_bytes(source.encode("utf-8"))
            source = raw
        before = source.read_bytes()
        out = self.case / "result"
        cmd = [sys.executable, "-B", UI / "scripts/aace_hello.py", "--source", source,
               "--profiles", CONFIG.profiles, "--sdk", self.case if missing else CONFIG.sdk,
               "--cli", CONFIG.cli, "--out", out]
        if window or reject:
            cmd += ["--host", CONFIG.host, "--hold-ms", "500"]
        else:
            cmd.append("--no-window")
        p = subprocess.run(cmd, cwd=self.case, capture_output=True, timeout=9)
        (self.case / "stderr.txt").write_bytes(p.stderr)
        self.assertEqual(source.read_bytes(), before)
        if reject:
            self.assertEqual(p.returncode, 1)
            self.assertIn(reject, p.stderr.decode("utf-8", "replace"))
            self.assertFalse((out / "launched.json").exists())
            self.assertFalse((out / "view.json").exists())
            return
        self.assertEqual(p.returncode, 0, p.stderr)
        receipt = json.loads((out / "run.json").read_bytes())
        self.assertEqual(receipt["ace_impl"], "auto")
        self.assertEqual(receipt["race_invocations"], 0)
        self.assertEqual(receipt["aav_live_allocs"], 0)
        view = json.loads((out / "view.json").read_bytes())
        self.assertEqual(view["text"], expected)
        self.assertTrue(receipt["aav_result"].endswith("|" + expected))
        if window:
            actual = json.loads((out / "window.json").read_bytes())
            self.assertEqual(actual["text"], expected)
            self.assertGreater(actual["frames"], 0)
        return view

    def test_hello(self):
        self.invoke(MIN / "app.at", "Hello", window=True)

    def test_body(self):
        self.invoke(MIN / "app-body.at", "你好 Auto", window=True)

    def test_original(self):
        self.assertEqual(self.invoke(DEMO, "Hello, World!", window=True), {
            "text": "Hello, World!", "theme": "Auto", "dark": False,
            "style": "text-4xl font-bold text-primary", "selectable": True,
            "container_style": "p-8 items-center bg-background text-foreground",
        })

    def test_theme(self):
        source = DEMO.read_text(encoding="utf-8").replace('"Auto"', '"Solarized"')
        view = self.invoke(source.replace("= false", "= true"), "Hello, World!")
        self.assertTrue(view["dark"])
        self.assertEqual(view["theme"], "Solarized")

    def test_computed_text(self):
        self.invoke('fn label(n int) str {\n'
                    '    if n == 42 { return "ok | 42" }\n    return "wrong"\n}\n'
                    'node Demo { view { text label(6 * 7) {} } }', "ok | 42")

    def test_separate_aav_event_dispatch(self):
        # This sibling fixture is an event program. Exercise the SDK directly
        # and keep this check separate from the static projection/window.
        from aace_hello import parse_component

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

    def test_missing_sdk(self):
        self.invoke(MIN / "app.at", reject="AAC/AAV rejected", missing=True)

    def test_no_dropped_events(self):
        self.invoke(MIN / "app-a2r.at", reject="does not handle events")

    def test_no_dropped_sibling(self):
        self.invoke('node App { view {\n text "a" {}\n text "b" {}\n} }',
                    reject="expected exactly one child")

    def test_bad_parse(self):
        self.invoke('node App { view { text "missing } }', reject="parser diagnostics")

    def test_type_check(self):
        self.invoke("node App { view { text 43 {} } }", reject="source.type-mismatch")


if __name__ == "__main__":
    parser = argparse.ArgumentParser(description=__doc__)
    for flag in ("cli", "sdk", "profiles", "host", "out"):
        parser.add_argument("--" + flag, type=lambda s: Path(s).resolve(), required=True)
    CONFIG, names = parser.parse_known_args()
    unittest.main(argv=[sys.argv[0], *names])

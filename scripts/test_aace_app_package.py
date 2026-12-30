"""Local, compiler-independent checks for original source inventories."""
from hashlib import sha256
import json
import os
from pathlib import Path
import shutil
from tempfile import TemporaryDirectory
import unittest

from aace_app_package import resolve_app
from aace_ui_package import OFFICIAL, official_themes


class Package(unittest.TestCase):
    def setUp(self):
        tmp = TemporaryDirectory()
        self.addCleanup(tmp.cleanup)
        self.base = Path(tmp.name)
        self.root = self.base / "app with spaces"
        self.front = self.root / "src/front"
        self.front.mkdir(parents=True)
        self.pac = self.root / "pac.at"
        self.pac.write_text('name: "demo"\nversion: "1.0.0"\n', encoding="utf-8")
        self.entry = self.write("app", 'use b: answer\nwidget App { view { text answer() } }')
        self.write("b", 'use c: helper\npub fn answer() int { return helper() }')
        self.write("c", 'fn private() int { return 42 }\npub fn helper() int { return private() }')

    def write(self, module, source):
        path = self.front / (module + ".at")
        path.write_bytes(source.encode())
        return path

    def test_style_reference_ranges_and_exports(self):
        self.write("b", 'pub style badge(size: str = "text-sm") = "p-2 {size}"')
        self.write("app", 'use b: badge\nstyle title = badge(size: "text-xl")\nwidget App {}')
        module = resolve_app(self.root)["modules"]["app"]
        style, widget = module["declarations"]
        body = self.entry.read_bytes()[style["body_start"]:style["end"]]
        self.assertEqual(body, b'badge(size: "text-xl")')
        self.assertEqual(widget["name"], "App")

    def test_desktop_package_identity(self):
        from aace_app_window import package_id
        for name, expected in (("calculator", "auto-calc"), ("profile-card", "auto-profile-card"),
                               ("auto-sample", "auto-sample")):
            self.assertEqual(package_id({"name": name}), expected)
        for name in ("..", "../other", "d:/a", "a/b", "x\\y", ""):
            with self.assertRaisesRegex(ValueError, "invalid desktop package"):
                package_id({"name": name})

    def test_entry_paths_and_transitive_order(self):
        result = resolve_app(self.root)
        self.assertEqual(result, resolve_app(self.pac))
        self.assertEqual(result, resolve_app(self.entry))
        self.assertEqual(result["order"], ["c", "b", "app"])
        self.assertEqual(result["modules"]["c"]["exports"], ["helper"])
        self.assertEqual(result["modules"]["b"]["imports"], {"c": ["helper"]})
        self.assertEqual(result["summary"]["functions"], 3)
        self.assertEqual(json.loads(json.dumps(result)), result)

    def test_byte_ranges_hide_comments_and_strings(self):
        raw = ('// 中文 use lost: xyz\r\n/* pub fn fake() { */\r\n'
               'pub fn helper() str { return "use absent: x, }" }')
        self.write("c", raw)
        module = resolve_app(self.entry)["modules"]["c"]
        decl, = module["declarations"]
        self.assertEqual(raw.encode()[decl["start"]:decl["end"]], raw.splitlines()[-1].encode())
        self.assertEqual(decl["signature"], "pub fn helper() str")
        self.assertFalse(module["imports"])

    def test_missing_transitive_module(self):
        self.write("b", "use gone: f\npub fn answer() int { return f() }")
        with self.assertRaisesRegex(ValueError, "missing module gone"):
            resolve_app(self.root)

    def test_pre_export_sibling_only(self):
        self.write("c", "fn helper() int { return 42 }")
        app = resolve_app(self.root)
        self.assertEqual(app["modules"]["b"]["legacy_imports"], {"c": ["helper"]})
        self.assertEqual(app["modules"]["c"]["exports"], [])
        self.write("c", "fn helper() int { return 42 }\npub fn other() {}")
        with self.assertRaisesRegex(ValueError, "private:"):
            resolve_app(self.root)
        dep = self.root / "vendor/lib"
        (dep / "src/front").mkdir(parents=True)
        (dep / "pac.at").write_bytes(b'name: "lib"\nversion: "1"\n')
        (dep / "src/front/c.at").write_bytes(b"fn helper() int { return 42 }")
        with self.pac.open("a", encoding="utf-8") as f:
            f.write('dep lib { path: "vendor/lib" }\n')
        self.write("b", "use lib.c: helper\npub fn answer() int { return helper() }")
        with self.assertRaisesRegex(ValueError, "private:"):
            resolve_app(self.root)

    def test_module_import_and_array_result(self):
        self.write("b", "use c\npub fn answer() ?[]int { return [] }")
        self.assertEqual(resolve_app(self.root)["modules"]["b"]["imports"], {"c": []})
        self.write("b", "use c\npub fn answer() [bad]int { return [] }")
        with self.assertRaisesRegex(ValueError, "return type"):
            resolve_app(self.root)

    def test_demo_does_not_reuse_product_identity(self):
        from aace_app_window import package_id
        demo = Path(__file__).resolve().parents[1] / "examples/ui/011-calculator"
        self.assertEqual(package_id(resolve_app(demo)), "auto-calculator")

    def test_hidden_or_missing_symbol(self):
        for symbol, message in [("private", "private:"), ("absent", "does not export")]:
            self.write("b", f"use c: {symbol}\npub fn answer() int {{ return {symbol}() }}")
            with self.assertRaisesRegex(ValueError, message):
                resolve_app(self.root)

    def test_collisions(self):
        for source in ("use c: helper, helper", "use c: helper\nfn helper() {}",
                       "use c: helper\nuse b: helper", "fn helper() {}\npub fn helper() {}"):
            self.write("app", source)
            with self.assertRaisesRegex(ValueError, "conflicting declaration/import"):
                resolve_app(self.entry)

    def test_cycle(self):
        self.write("c", "use b: answer\npub fn helper() int { return answer() }")
        with self.assertRaisesRegex(ValueError, "app -> b -> c -> b"):
            resolve_app(self.entry)

    def test_unused_inputs_checked_and_identity_relocates(self):
        self.write("spare", "pub fn spare() {}")
        original = resolve_app(self.root)
        self.assertEqual(original["unreferenced"], ["spare"])
        copy = self.base / "副本"
        shutil.copytree(self.root, copy)
        self.assertEqual(original["package_sha256"], resolve_app(copy)["package_sha256"])
        self.write("spare", "pub fn spare() { }")
        self.assertNotEqual(original["package_sha256"], resolve_app(self.root)["package_sha256"])
        self.write("spare", "use missing: f")
        with self.assertRaisesRegex(ValueError, "missing module"):
            resolve_app(self.root)

    def test_imported_theme_requires_declared_package(self):
        self.write("app", "use themes.themes: Auto\nwidget App {}")
        with self.assertRaisesRegex(ValueError, "requires a pac.at"):
            resolve_app(self.root)
        shutil.copytree(OFFICIAL, self.root / "vendor/themes")
        with self.pac.open("a", encoding="utf-8") as f:
            f.write('dep themes { path: "vendor/themes" }\n')
        result = resolve_app(self.entry)
        self.assertEqual(result["themes"]["imports"], ["Auto"])
        self.assertEqual(result["themes"]["identity_digest"], official_themes()["identity_digest"])
        self.write("app", "use themes.themes: Missing\nwidget App {}")
        with self.assertRaisesRegex(ValueError, "unknown theme"):
            resolve_app(self.root)

    @unittest.skipUnless(os.environ.get("AUTO_CALC_ROOT"), "set AUTO_CALC_ROOT for original Calc")
    def test_original_calc(self):
        root = Path(os.environ["AUTO_CALC_ROOT"])
        result = resolve_app(root)
        self.assertEqual(set(result["order"]), {"app", "prog_util", "math_util", "dec_util",
                                                "format_util", "expr_util", "hist_util"})
        self.assertFalse(result["unreferenced"])
        self.assertEqual(result["order"][-1], "app")
        self.assertEqual(result["summary"]["imported_names"], 159)
        self.assertEqual(result["summary"]["exports"], 184)
        self.assertEqual(result["summary"]["functions"], 282)
        self.assertEqual(result["summary"]["styles"], 53)
        self.assertEqual(result["themes"]["imports"], ["Auto"])
        self.assertEqual(result["themes"]["identity_digest"], official_themes()["identity_digest"])
        self.assertIn("styles", result["dependencies"]["stylekit"]["modules"])
        for module in result["modules"].values():
            data = Path(module["path"]).read_bytes()
            self.assertEqual(sha256(data).hexdigest(), module["sha256"])
            for decl in module["declarations"]:
                raw = data[decl["start"]:decl["body_start"]]
                self.assertEqual(raw.decode().rstrip(), decl["signature"])
                self.assertLessEqual(decl["end"], len(data))


if __name__ == "__main__":
    unittest.main()

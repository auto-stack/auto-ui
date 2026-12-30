"""Check component lowering on original parser output and independent in-memory edits."""
import argparse
from pathlib import Path
import subprocess
import sys
import time
import unittest

UI = Path(__file__).resolve().parents[1]
CONFIG = None


@unittest.skipUnless(__name__ == "__main__", "pass an explicit parser path")
class Components(unittest.TestCase):
    def setUp(self):
        from aace_ui import read_tree
        from aace_ui_hir import component_hir, lower_scalars
        from aace_ui_package import resolve_themes
        from aace_view import ViewProgram

        self.t0 = time.monotonic()
        self.lower, self.hir = lower_scalars, component_hir
        source = UI / "examples/ui/002-counter/src/front/app.at"
        raw = subprocess.check_output([CONFIG.frontend, source], timeout=6)
        report, marker, extra = raw.decode().partition("\nEND_AST\n")
        self.assertTrue(marker and not extra)
        self.tree = read_tree(source.read_bytes(), report + "\n")
        self.package = resolve_themes(source, self.tree)
        self.layout = ViewProgram(self.tree).blueprint()
        self.assign = next(n for n in self.tree.walk() if n.kind == "age-view-assign-stmt")
        self.body = self.assign.one(role="rhs")

    def tearDown(self):
        print(f"{self.id()} {time.monotonic()-self.t0:.4f}s")

    def compile(self):
        return self.lower(self.hir(self.tree, self.layout, self.package))

    def edit(self, node, value):
        # Test the semantic check independently of lexical/parser diagnostics.
        node.source = value.encode()
        node.start, node.end = 0, len(node.source)

    def test_step_is_from_expression(self):
        self.edit(self.body, "37")
        result = self.compile()
        name = self.layout["view"]["children"][1]["children"][0]["event"]
        fn = result["handlers"][name][0]["function"]
        self.assertEqual(next(f["expr"] for f in result["functions"] if f["name"] == fn), "x - 37")
        self.assertEqual(len(result["handlers"]), 9)

    def test_undefined_slot(self):
        self.edit(self.assign.one(role="field"), "other")
        with self.assertRaisesRegex(ValueError, "unknown field"):
            self.compile()

    def test_reject_wrong_and_out_of_range_values(self):
        for raw in ("true", '"3"', "2147483648", "3 + 1"):
            self.edit(self.body, raw)
            with self.assertRaisesRegex(ValueError, "type-mismatch"):
                self.compile()

    def test_missing_template_field(self):
        target = next(n for n in self.tree.walk() if n.kind == "age-text-bare")
        self.edit(target.one(role="text"), "`" + "$" + "{.nope}`")
        with self.assertRaisesRegex(ValueError, "invalid model interpolation"):
            self.compile()

    def test_undeclared_event_theme(self):
        self.package["imports"] = ["Auto"]
        with self.assertRaisesRegex(ValueError, "undeclared theme"):
            self.compile()

    def test_implicit_theme(self):
        self.layout["design"]["theme"] = None
        self.package["imports"] = ["Solarized"]
        with self.assertRaisesRegex(ValueError, "undeclared theme"):
            self.compile()


if __name__ == "__main__":
    parser = argparse.ArgumentParser(description=__doc__)
    parser.add_argument("--lang", type=Path, default=UI.parent / "auto-lang")
    parser.add_argument("--frontend", type=Path, required=True)
    CONFIG, rest = parser.parse_known_args()
    sys.path.insert(0, str(CONFIG.lang / "scripts"))
    unittest.main(argv=[sys.argv[0], *rest])

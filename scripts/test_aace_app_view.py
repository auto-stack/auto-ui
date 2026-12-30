"""Declaration and layout tests without launching Cargo or opening a window."""

import os
from pathlib import Path
import unittest

from aace_app_package import resolve_app
from aace_app_view import emit


PACKAGE = {
    "entry_module": "app",
    "modules": {
        "app": {"imports": {"themes.themes": ["Auto"], "util": ["label"]}},
        "util": {"declarations": [
            {"kind": "fn", "name": "label", "signature": "pub fn label(s str, n int) str"}
        ]},
    },
}
SOURCE = '''
style card = "w-72"
style active = "w-full"
widget App {
    msg {
        Init, Add(int), Input(str), Toggle
    }
    model {
        var dark bool = true
        var n int = -2
        var s str = "示例"
    }
    computed {
        offset => if .dark { 32 } else { 0 }
        caption => label(.s, .offset + 1)
        title => .n.to_string() + "D"
    }
    design {
        theme: "Auto"
        mode: if .dark { "dark" } else { "light" }
    }
    view {
        col {
            style: if .dark { card } else { active }
            if .n != 0 {
                text .caption
                input .s { oninput: .Input }
            }
            grid { cols: 2 gap: 1
                grid-item { button .title { onclick: .Add(2) } }
            }
        }
    }
    bind {
        "Ctrl+d" -> .Toggle
    }
    on {
        .Toggle -> { .dark = !.dark }
    }
}
'''


class View(unittest.TestCase):
    def test_typed_emission(self):
        code, data = emit(SOURCE, PACKAGE)
        self.assertEqual(data["computed"], dict(offset="i32", caption="String", title="String"))
        self.assertEqual(data["inputs"], ["Input"])
        self.assertEqual(data["keys"], {"Ctrl+d": "Toggle"})
        for text in ('n: -2', '"示例".to_string()', 'style(if self.dark { "w-72" } else { "w-full" })',
                     'self.handle(msg)', 'AppMsg::Add(2)', '.on_text(AppMsg::Input)',
                     'label(self.s.clone(), (self.offset() + 1))', 'self.projections.offset.get_or_init'):
            self.assertIn(text, code)
        # The checked application module exclusively owns event semantics.
        changed, _ = emit(SOURCE.replace(".dark = !.dark", ".dark = false"), PACKAGE)
        self.assertEqual(changed, code)

    def test_reject_unresolved_or_incompatible_bindings(self):
        for old, new, reason in [
            (".offset + 1", ".missing", "unknown"),
            ("label(.s", "label(.n", "expected String"),
            ("{ 0 }", '{ "0" }', "different result types"),
            ("{ card }", "{ missing }", "unknown style"),
            ("onclick: .Add", "onclick: .Gone", "unknown message"),
            ("oninput: .Input", "oninput: .Add", "requires a string"),
            ('"Ctrl+d" -> .Toggle', '"Ctrl+d" -> .Add', "invalid key route"),
            ('theme: "Auto"', 'theme: "Other"', "undeclared theme"),
        ]:
            with self.subTest(new=new), self.assertRaisesRegex(ValueError, reason):
                emit(SOURCE.replace(old, new), PACKAGE)

    @unittest.skipUnless(os.environ.get("AUTO_CALC_ROOT"), "set AUTO_CALC_ROOT for original Calc")
    def test_complete_original_calc(self):
        package = resolve_app(Path(os.environ["AUTO_CALC_ROOT"]))
        original = Path(package["entry"]).read_bytes()
        code, inventory = emit(original.decode("utf-8"), package)
        self.assertEqual(inventory["controls"], {
            "button": 239, "input": 5, "grid": 6, "grid-item": 97,
            "if": 74, "text": 38, "col": 8, "row": 38,
        })
        self.assertEqual({key: len(inventory[key]) for key in
                          ("computed", "fields", "messages", "styles", "keys")},
                         dict(computed=85, fields=53, messages=109, styles=53, keys=52))
        self.assertEqual(code.count(".on_text("), 5)
        self.assertEqual(code.count(".on_click("), 239)
        self.assertIn("View::center(View::scrollable(", code)
        self.assertIn('.style("w-full h-full bg-muted")', code)
        self.assertEqual(code.count("crate::display_text("), 38)
        self.assertIn(".style(if self.compact", code)
        self.assertEqual(original, Path(package["entry"]).read_bytes())


if __name__ == "__main__":
    unittest.main()

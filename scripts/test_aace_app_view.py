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
    def demo(self, number):
        folder = Path(__file__).resolve().parents[1] / "examples/ui"
        package = resolve_app(next(folder.glob(f"{number:03}-*")))
        src = Path(package["entry"]).read_text(encoding="utf-8")
        return src, package

    def test_static_design_and_explicit_click_routes(self):
        code, view = emit(*self.demo(1))
        self.assertFalse(view["synthetic"])
        self.assertEqual(view["theme_field"], "theme_name")
        self.assertIn("assert!(app.__init_fields())", code)
        self.assertIn("crate::record_initial(&app)", code)
        self.assertNotIn("AppMsg::Init", code)
        self.assertIn('.with_selectable(true)', code)
        code, view = emit(*self.demo(2))
        self.assertEqual(view["synthetic"], {"__Click0": [], "__Click1": [], "__Click2": []})
        self.assertEqual(view["keys"]["Home"], "Reset")
        self.assertIn('View::button("+").on_click(|_| AppMsg::__Click2)', code)
        self.assertIn('format!("Counter: {}", self.count)', code)
        self.assertIn('theme::publish_design_candidate(', code)

    def test_bound_doubles_and_partial_edits(self):
        code, view = emit(*self.demo(3))
        self.assertEqual(view["fields"]["fahrenheit"], "f64")
        self.assertEqual(view["inline_inputs"], {
            "celsius": "__Input_celsius", "fahrenheit": "__Input_fahrenheit"})
        self.assertIn('self.__number_text("celsius", self.celsius)', code)
        self.assertIn('text.parse::<f64>().is_ok_and(f64::is_finite)', code)
        self.assertIn('.on_text(AppMsg::__Input_fahrenheit)', code)
        self.assertNotIn('math.round', code)

    def test_static_buttons_and_images(self):
        code, view = emit(*self.demo(4))
        self.assertEqual(view["synthetic"], {"__NoAction": []})
        self.assertEqual(code.count('.on_click(|_| AppMsg::__NoAction)'), 2)
        self.assertIn('View::image_styled(format!("{}", self.avatar_url)', code)
        self.assertIn('assert!(app.__init_fields())', code)

    def test_badges_paint_their_background_around_text(self):
        code, _ = emit(*self.demo(8))
        self.assertIn('View::container(crate::display_text("RECOMMENDED", "text-primary-foreground ', code)
        self.assertIn('.style("px-2.5 py-0.5 bg-primary rounded-full mb-1")', code)
        code, _ = emit(*self.demo(4))
        self.assertIn('.with_selectable(true)).style("px-3 py-1 bg-secondary rounded-full")', code)

    def test_password_mask_and_snapshot(self):
        src, package = self.demo(5)
        code, view = emit(src, package)
        self.assertEqual(view["sensitive_fields"], ["password"])
        self.assertIn('.password().style(', code)
        self.assertIn('SENSITIVE_MESSAGES: &[&str] = &["__Input_password"]', code)
        self.assertNotIn('m.insert("password".to_string()', code)
        self.assertIn('m.insert("password_error".to_string()', code)
        self.assertIn('if self.email_error != ""', code)
        with self.assertRaisesRegex(ValueError, "unsupported input type"):
            emit(src.replace('type: "password"', 'type: "unknown"'), package)

    def test_hero_and_article_props(self):
        code, _ = emit(*self.demo(6))
        self.assertIn('theme::set_accent_name(&self.accent_color)', code)
        self.assertIn('style(if self.dark_mode', code)
        code, view = emit(*self.demo(8))
        self.assertEqual(view["controls"]["span"], 44)
        self.assertIn('AppMsg::BuyPlan3', code)
        code, _ = emit(*self.demo(9))
        self.assertEqual(code.count('base_defaults::button_default("ghost", "")'), 3)

    def test_style_dependencies_and_progress(self):
        src, package = self.demo(7)
        code, view = emit(src, package)
        self.assertEqual(view["resolved_styles"]["hint_sm"], '"text-xs text-muted-foreground"')
        self.assertEqual(view["resolved_styles"]["stat_value"], '"font-semibold text-foreground text-sm"')
        self.assertIn('View::progress_bar_styled(self.target_progress as f32 / 100_f32', code)
        self.assertEqual(view["controls"]["spacer"], 11)
        with self.assertRaisesRegex(ValueError, "unknown style argument"):
            emit(src.replace("section_title(size:", "section_title(width:"), package)
        with self.assertRaisesRegex(ValueError, "positive max"):
            emit(src.replace("max: 100", "max: 0"), package)
        package["dependencies"]["stylekit"]["modules"]["styles"]["sha256"] = "0"*64
        with self.assertRaisesRegex(ValueError, "dependency changed"):
            emit(src, package)

    def test_read_only_record_iteration_and_implicit_input(self):
        src, package = self.demo(10)
        code, view = emit(src, package)
        self.assertEqual(len(view["records"]["faqs"]), 4)
        self.assertEqual(view["controls"]["for"], 1)
        self.assertEqual(set(view["inline_inputs"]), {"email", "name", "message"})
        self.assertIn('for (row_index, row_item)', code)
        self.assertIn('row_index < 4_usize - 1', code)
        self.assertIn('.controlled("message".into()).on_text(AppMsg::__Input_message)', code)
        self.assertIn('.height(80).style("text-foreground placeholder-muted-foreground")', code)
        with self.assertRaisesRegex(ValueError, "unknown record field"):
            emit(src.replace("span f.q", "span f.missing"), package)
        with self.assertRaisesRegex(ValueError, "inconsistent record fields"):
            emit(src.replace("{ q:", "{ other:", 1), package)

    def test_imported_projections_and_inferred_key_routes(self):
        src, package = self.demo(11)
        code, view = emit(src, package)
        self.assertEqual(view["controls"]["button"], 71)
        self.assertEqual(view["computed"]["pline"], "String")
        self.assertIn("pline_calc(self.", code)
        self.assertEqual(len(view["inferred_messages"]), 21)
        self.assertEqual(view["inferred_messages"]["Copy"], [])
        self.assertNotIn("Copy", view["messages"])
        self.assertIn(".on_click(|_| AppMsg::Copy)", code)
        self.assertIn('"A" => Some(AppMsg::KeyA)', code)
        with self.assertRaisesRegex(ValueError, "invalid key route"):
            emit(src.replace(".KeyA -> {", ".Other -> { // .KeyA ->"), package)

    def test_typed_arrays_tuple_payload_and_tick(self):
        src, package = self.demo(12)
        code, view = emit(src, package)
        self.assertEqual(view["messages"]["AQuick"], ["i32", "i32"])
        self.assertEqual(view["fields"]["offsets"], "Vec<i32>")
        self.assertEqual(view["fields"]["w_rows"], "Vec<String>")
        self.assertIn("in self.w_rows.iter().enumerate()", code)
        self.assertIn(".on_click(|_| AppMsg::AQuick(7, 30))", code)
        self.assertIn("serde_json::from_str::<(i32, i32)>", code)
        self.assertIn("Some(AppMsg::Tick)", code)
        self.assertIn("u32::try_from(self.interval).ok().filter(|ms| *ms > 0)", code)
        for old, new, error in [
            (".AQuick(7, 30)", '.AQuick(7, "30")', "invalid i32"),
            (".AQuick(7, 30)", ".AQuick(7)", "expected ,"),
            ("[8, 0, -5", '[8, 0, "5"', "invalid i32"),
            ("offsets []int", "offsets []other", "unsupported array element"),
        ]:
            with self.subTest(new=new), self.assertRaisesRegex(ValueError, error):
                emit(src.replace(old, new), package)

    def test_svg_and_named_view(self):
        src, package = self.demo(12)
        code, view = emit(src, package)
        self.assertEqual(view["controls"]["svg"], 2)
        self.assertEqual(code.count("svgdoc:<svg "), 2)
        self.assertEqual(code.count("<circle "), 7)
        self.assertEqual(code.count("<line "), 22)
        self.assertIn("pub fn view_mini(&self) -> View<AppMsg>", code)
        self.assertIn('self.h_rot.replace("&","&amp;")', code)
        for old, new, error in [
            ("transform: .h_rot", "transform: .interval", "SVG string attribute"),
            ("transform: .h_rot", "onclick: .h_rot", "invalid line attribute"),
            ("line (x1:", "unknown (x1:", "unsupported SVG primitive"),
        ]:
            with self.subTest(new=new), self.assertRaisesRegex(ValueError, error):
                emit(src.replace(old, new, 1), package)

    def test_mutable_record_columns_and_scroll(self):
        src, package = self.demo(14)
        code, view = emit(src, package)
        self.assertEqual(view["fields"]["hourly"], "Vec<serde_json::Value>")
        self.assertIs(view["records"]["hourly"][0]["now"], True)
        self.assertEqual(view["controls"]["text"], 88)
        self.assertEqual(code.count("in self.daily.iter().enumerate()"), 2)
        self.assertIn('if row_item["time"].as_str()', code)
        self.assertEqual(code.count("ScrollAxes::X"), 5)
        self.assertEqual(code.count("ScrollAxes::Y"), 1)
        for old, new, error in [
            ('axis: "x"', 'axis: "z"', "unsupported scroll axis"),
            ("if d.day", "if d.other", "unknown record field"),
            ("now: false", 'now: "false"', "inconsistent record type"),
            ('style: "w-full gap-3"', 'style: "w-full"', "duplicate declaration style"),
        ]:
            with self.subTest(new=new), self.assertRaisesRegex(ValueError, error):
                emit(src.replace(old, new, 1), package)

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

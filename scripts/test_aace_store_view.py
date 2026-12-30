"""Native Store view generation on the original 016–019 examples."""
from pathlib import Path
import unittest

from aace_app import resolve_app
from aace_store_ir import Program
from aace_store_package import Reader, lex
from aace_store_view import Layout


ROOT = Path(__file__).resolve().parents[1] / "examples/ui"


class StoreView(unittest.TestCase):
    def emit(self, example):
        layout = Layout(Program(resolve_app(ROOT / example)))
        code, view = layout.emit()
        return layout, code, view

    def test_calendar_projection_and_keyboard(self):
        layout, code, view = self.emit("016-calendar")
        self.assertEqual(view["controls"]["grid-item"], 2)
        self.assertIn("View::grid().cols(7)", code)
        self.assertIn('View::row().style("w-full justify-center").child(View::Button', code)
        for query in ("date_valid", "in_bounds", "weekday_header"):
            symbol = layout.p.names["date_util", query].symbol
            self.assertIn(f"self.query_{symbol}(vec![", code)
        self.assertEqual(view["messages"]["date_picker_Key"], ["str", "str"])
        self.assertIn("date_picker_Key(String,String)", code)
        self.assertIn("ButtonKeyboard", code)
        self.assertIn("fn take_focus_request", code)
        self.assertIn('"Edit" => format!("auto_input_{}_0_false"', code)
        layout.module = "date_picker"
        with self.assertRaisesRegex(ValueError, "incorrect event payload"):
            layout.action(("call", ("model", "Key"), [("lit", "enter")]))

    def test_chat_inputs_and_timer(self):
        _, code, view = self.emit("017-chat")
        self.assertEqual(view["inputs"], ["chat_sidebar_local_query", "composer_draft"])
        for callback in ("chat_sidebar_Input_local_query", "composer_Input_draft"):
            self.assertEqual(view["messages"][callback], ["str"])
            self.assertIn(f".on_text(AppMsg::{callback})", code)
        self.assertIn(".on_submit(AppMsg::composer_DoSend)", code)
        self.assertIn("onclick:AppMsg::chat_sidebar_SelectContact(", code)
        self.assertIn("Some(AppMsg::ClockTick)", code)
        self.assertIn("Some(1000)", code)
        self.assertIn('View::row().style("w-auto bg-primary px-4', code)
        self.assertIn('"text-sm text-primary-foreground break-words"', code)

    def test_book_pages_and_validation(self):
        layout, code, view = self.emit("018-book-reader")
        self.assertEqual(view["routes"], layout.p.package["routes"])
        self.assertEqual(view["media_pages"], [])
        self.assertIn('style("w-full min-h-0 flex flex-1 flex-col")', code)
        self.assertIn('AppMsg::__Navigate("/settings".to_owned())', code)
        self.assertIn('Some(("pages.reading", _)) => self.page_pages_reading()', code)
        self.assertIn(".on_text(AppMsg::pages_bookshelf_Input_new_title)", code)
        self.assertIn("View::progress_bar_styled", code)
        self.assertIn('format!("w-[{}%]"', code)
        for src, error in (
            (b'link(to: "/missing") {}', "unknown route link"),
            (b'grid(cols: 0) {}', "invalid grid size"),
            (b'grid(cols: 1, cols: 2) {}', "duplicate attribute"),
            (b'grid-item { text "a" text "b" }', "grid-item expects one child"),
        ):
            with self.subTest(src=src), self.assertRaisesRegex(ValueError, error):
                layout.node(Reader(lex(src)))

    def test_video_redraw_is_limited_to_watch_page(self):
        _, code, view = self.emit("019-video-app")
        self.assertEqual(view["media_pages"], ["pages.watch"])
        self.assertIn('style("w-full min-h-0 flex flex-col")', code)
        self.assertIn('"font-medium text-foreground/80 text-xs"', code)
        self.assertIn("crate::aace_video_src(", code)
        self.assertIn("View::Video {", code)
        self.assertIn(".with_overflow_scroll()", code)
        self.assertIn(".axes(auto_ui_runtime::ui::scroll::ScrollAxes::X)", code)
        self.assertNotIn("overflow-x-auto", code)
        self.assertIn('matches!(resolve_route(&self.route), Some(("pages.watch", _))).then_some(33)', code)
        self.assertIn("if matches!(msg, AppMsg::__NoAction) { return; }", code)
        self.assertIn("onclick:AppMsg::__NoAction, disabled:true", code)


if __name__ == "__main__":
    unittest.main()

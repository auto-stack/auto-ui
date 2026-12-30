"""Regression checks for the local Store package compiler.

Run with python -B -m unittest test_aace_store from auto-ui/scripts.
Set AACE_UI_FRONTEND to also run the original sources through the AGE binary.
The tests never write into an example or open the user's desktop profile.
"""
from copy import deepcopy
from hashlib import sha256
import os
import sys
from unittest.mock import patch
from pathlib import Path
from tempfile import TemporaryDirectory
import unittest

from aace_app_package import resolve_app
from aace_store_compile import bindings, emit_store
from aace_store_frontend import canonical
from aace_store_ir import Program
from aace_store_package import is_store, lex, Reader
from aace_store_view import Layout

ROOT = Path(__file__).resolve().parents[1] / "examples/ui"
TODO, NOTES = ROOT / "013-todo", ROOT / "015-notes"


def source(package, name="app"):
    return Path(package["modules"][name]["path"]).read_bytes()


class Store(unittest.TestCase):
    def edited(self, root, name, before, after):
        folder = TemporaryDirectory()
        self.addCleanup(folder.cleanup)
        package = resolve_app(root)
        raw = source(package, name)
        changed = raw.replace(before.encode(), after.encode(), 1)
        self.assertNotEqual(raw, changed)
        path = Path(folder.name) / (name + ".at")
        path.write_bytes(changed)
        package["modules"][name].update(path=str(path), sha256=sha256(changed).hexdigest())
        return package

    def test_dependency_closure(self):
        for root, names in ((TODO, {"app", "todo_list", "todo_store", "types"}),
                            (NOTES, {"app", "notes_store", "types", "sidebar", "editor",
                                     "tag_text", "tag_input"})):
            with self.subTest(root=root.name):
                self.assertTrue(is_store(root))
                package = resolve_app(root)
                self.assertEqual(set(package["order"]), names | {"back.api", "back.db"})
                self.assertEqual(package["entry_module"], package["order"][-1])
                program = Program(package)
                self.assertEqual(len(program.functions), len(program.units))
                for name, item in package["modules"].items():
                    data = source(package, name)
                    self.assertEqual(sha256(data).hexdigest(), item["sha256"])
                    for decl in item["declarations"]:
                        key = decl["name"]
                        if decl["kind"] == "fn":
                            self.assertIn((name, key), program.names)
                        if decl["kind"] == "widget":
                            self.assertEqual(program.widgets[key], name)
                self.assertIn("back.api", package["modules"]["back.db"]["imports"])
                self.assertIn("back.db", package["modules"]["back.api"]["imports"])

    def test_original_byte_spans_and_age_projection(self):
        notes = resolve_app(NOTES)
        raw = source(notes, "sidebar")
        checked, metadata = canonical(raw)
        self.assertEqual([m["name"] for m in metadata], ["NoteRow"])
        self.assertIn(b"widget NoteRow", checked)
        self.assertIn(b".SelectNote(k)", checked)
        marker = metadata[0]["offset"]
        self.assertTrue(raw[marker:].startswith(b"view fn NoteRow"))
        for token in lex(raw):
            self.assertEqual(raw[token.start:token.end].decode(), token.text)
        data = source(notes, "back.api")
        checked, attrs = canonical(data)
        self.assertNotIn(b"#[api(", checked)
        self.assertEqual(len(data), len(checked))
        self.assertEqual({a["function"] for a in attrs if a["kind"] == "api"},
                         {d["name"] for d in notes["modules"]["back.api"]["declarations"]
                          if d["kind"] == "fn" and data[d["start"]:].startswith(b"#[api(")})
        with self.assertRaisesRegex(ValueError, "api metadata"):
            canonical(b'#[api(method = "GET")] pub fn foo() int { return 1 }')

    def test_todo_nested_store_views(self):
        package = resolve_app(TODO)
        program = Program(package)
        self.assertEqual(program.services, {"todo": "TodoFinished"})
        self.assertEqual(program.messages["todo_list_ToggleTodo"], ["int"])
        self.assertEqual(program.types["TodoCompletion"]["rows"], "[]Todo")
        component, inventory = emit_store(source(package).decode(), package)
        self.assertEqual(inventory["projections"], ["mini"])
        self.assertEqual(inventory["controls"]["checkbox"], 2)
        self.assertIn("AppMsg::todo_list_ToggleTodo", component)
        self.assertIn(".on_submit(AppMsg::AddTodo)", component)
        self.assertIn("pub fn view_mini(", component)
        self.assertNotIn("back_db_todos", inventory["fields"])
        for target in ("aav", "aac", "aa2r"):
            code = bindings(program, [range(len(program.functions))], target)
            self.assertIn('storage_get(DATABASE_KEY)', code)
            self.assertIn('if !self.temporary && self.db != db', code)
            self.assertIn('"create_todo" =>', code)
            self.assertEqual("vm::run_abc" in code, target == "aav")
            self.assertEqual("abc0::au" in code, target != "aav")
            self.assertIn(f'const TRACK: &str = "{"vm" if target == "aav" else "desktop"}";', code)

    def test_notes_package_widget_and_callback_ownership(self):
        p = Program(resolve_app(NOTES))
        self.assertEqual(p.outputs["tag_input"]["changed"], p.names["editor", "TagRequested"])
        self.assertEqual(p.callbacks["sidebar"]["on_toggle_dark_mode"], "ToggleDarkMode")
        self.assertIn("tag_input_contextId", p.input_fields)
        self.assertIn(("tag_text", "tag_trim"), p.names)
        self.assertIn(("tag_input", "Tick"), p.names)
        self.assertIn(("tag_input", "Commit"), p.names)
        component, inventory = Layout(p).emit()
        self.assertEqual(inventory["controls"]["TagInput"], 1)
        self.assertEqual(inventory["controls"]["NoteRow"], 2)
        self.assertIn(".controlled(\"notes_store_draft_body\".into())", component)
        self.assertIn("Some(AppMsg::tag_input_Tick)", component)
        self.assertIn(".on_submit(AppMsg::tag_input_Commit)", component)
        self.assertIn("AppMsg::sidebar_SelectNote", component)

    def test_stale_bytes_and_unknown_views_are_not_ignored(self):
        package = deepcopy(resolve_app(NOTES))
        package["modules"]["tag_text"]["sha256"] = "0" * 64
        with self.assertRaisesRegex(ValueError, "module changed: tag_text"):
            Program(package)
        package = self.edited(TODO, "app", 'h1 "todos"', 'bad_control "todos"')
        with self.assertRaisesRegex(ValueError, "unknown control bad_control"):
            Layout(Program(package)).emit()
        with self.assertRaisesRegex(ValueError, "not the package entry"):
            emit_store("", resolve_app(TODO))

    def test_unknown_service_call_and_record_mismatch(self):
        package = self.edited(TODO, "back.api", "db.all_todos()", "db.no_such_operation()")
        with self.assertRaisesRegex(ValueError, "no_such_operation"):
            Program(package)
        package = self.edited(TODO, "back.api", "text: str", "text: bool")
        with self.assertRaisesRegex(ValueError, "inconsistent record layout"):
            Program(package)
        package = self.edited(TODO, "app", "store.AddTodo()", "store.AddTodo(1)")
        with self.assertRaisesRegex(ValueError, "incorrect argument count"):
            Program(package)

    def test_balanced_tokens(self):
        tokens = lex('["[],中", /* } */ {x: 42}]'.encode())
        self.assertEqual(Reader(tokens).block("[")[0].text, '"[],中"')
        with self.assertRaisesRegex(ValueError, "mismatched"):
            Reader(lex(b"[{]}")).block("[")
        with self.assertRaisesRegex(ValueError, "unterminated"):
            lex(b"/* bad comment")

    @unittest.skipUnless(os.getenv("AACE_UI_FRONTEND"), "needs AACE_UI_FRONTEND")
    def test_age_all_original_store_modules(self):
        from aace_store_frontend import parse_store_module
        lang = Path(__file__).resolve().parents[2] / "auto-lang/scripts"
        self.enterContext(patch.object(sys, "path", [str(lang), *sys.path]))
        binary = Path(os.environ["AACE_UI_FRONTEND"]).resolve(strict=True)
        for root in TODO, NOTES:
            package = resolve_app(root)
            with TemporaryDirectory() as tmp:
                for name, item in package["modules"].items():
                    with self.subTest(root=root.name, name=name):
                        _, stats = parse_store_module(binary, Path(item["path"]), Path(tmp), name)
                        self.assertEqual(stats["source"], item["sha256"])
                        self.assertEqual(stats["source"] != stats["checked"],
                                         name in ("back.api", "sidebar"))


if __name__ == "__main__":
    unittest.main()

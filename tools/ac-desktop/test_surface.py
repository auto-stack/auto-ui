"""Fast offline CLI regressions. Build ac-surface and ac-store-bridge first."""
import json
import os
from pathlib import Path
import subprocess
import tempfile
import unittest

from store_root import compile_root, emit_surface


@unittest.skipUnless(os.environ.get("AC_SURFACE_BIN"), "set AC_SURFACE_BIN to the built frontend")
class SurfaceTests(unittest.TestCase):
    def setUp(self):
        t = tempfile.TemporaryDirectory()
        self.addCleanup(t.cleanup)
        self.tmp = Path(t.name)
        self.tool = Path(os.environ["AC_SURFACE_BIN"]).resolve(strict=True)

    def source(self, name, text):
        p = self.tmp/(name+".at")
        p.write_text(text, encoding="utf8")
        return p

    def test_record_with_string_member_is_not_a_named_string_action(self):
        src = self.source("app", """
type Profile {
    name Str
    years int
}
widget App {
    model { var title str = "" }
    msg { Receive(Profile), Edit(str) }
    on {
        .Receive(p) -> { .title = p.name }
        .Edit(t) -> { .title = t }
    }
    view { text .title }
}
""")
        doc = emit_surface(self.tool, self.tmp/"ui.json", [src], "App",
                           static=True, independent=True)
        code = doc["widgets"]["App"]["static_root"]["rust"]
        self.assertIn("Receive(Profile)", code)
        self.assertNotIn("AppMsg::Receive(a.to_string())", code)
        self.assertIn("AppMsg::Edit(a.to_string())", code)
        self.assertEqual(code.count("fn __ac_dispatch("), 1)

    def test_layout(self):
        src = self.source("layout", '''
widget App {
    model { var flag bool = true
            var query str = ""
            var list = ["abc", "def"] }
    msg { Change(str), Flip }
    computed { visible => .flag }
    bind { "F3" -> .Flip }
    view {
        col {
            input .query { oninput: .Change }
            if .visible { text "self.visible" } else { text "off" }
            for item in .list { text item }
            memo (deps: .query) { text .query }
        }
    }
    view mini { text "compact" }
    on {
        .Change(v) -> { .query = v }
        .Flip -> { .flag = !.flag }
    }
}
''')
        a = emit_surface(self.tool, self.tmp/"ui.json", [src])["widgets"]["App"]
        self.assertEqual(a["messages"]["Change"], ["String"])
        self.assertEqual(a["keys"]["F3"], ".Flip")
        self.assertIn("self.visible()", a["view"])
        self.assertIn('"self.visible"', a["view"])
        self.assertNotIn("compile_error!", a["view"])
        self.assertIn("compact", a["named_views"]["mini"])
        self.assertTrue({"#if", "#for", "#memo", "input"} <= a["controls"].keys())

    def test_routes(self):
        src = self.source("route", '''
widget App {
    routes { "/" -> use home
             "/info/:id" -> use info }
    view { col { link (to: "/info/3") { text "details" }
                 outlet } }
}
''')
        a = emit_surface(self.tool,self.tmp/"route.json",[src])["widgets"]["App"]
        self.assertTrue(a["router"])
        self.assertEqual(a["controls"]["#outlet"], 1)
        self.assertEqual(a["controls"]["#link"], 1)
        self.assertIn("/info/3", a["view"])

    def test_static_store_emits_dispatch_and_dynamic_style(self):
        store = self.source("notes", """
store Notes {
    msg { Init, Select(str) }
    model { var active str = "" }
    on {
        .Init -> { .active = "home" }
        .Select(text) -> { .active = text }
    }
}
""")
        app = self.source("app", """
use notes: Notes
widget App {
    msg { Choose(str), Reserved }
    model { var rows List = [] }
    view {
        col {
            for row in .rows {
                text "item" { style: if row.level == 2 { "font-bold" } else { "font-light" } }
            }
        }
    }
    on {
        .Init -> { store.Init() }
        .Choose(value) -> { store.Select(value) }
    }
}
""")
        data = emit_surface(self.tool, self.tmp/"app.json", [app,store], "App", static=True)
        root = data["widgets"]["App"]["static_root"]
        self.assertEqual(root["declarations"], ["Reserved"])
        self.assertNotIn("Reserved", root["events"])
        self.assertNotIn('__ac_dispatch("Reserved"', root["rust"])
        self.assertEqual(set(root["events"]), {"Init", "Choose"})
        self.assertIn('__ac_dispatch("Choose", &[serde_json::json!(arg0)])', root["rust"])
        self.assertIn('self.__ac.0.borrow_mut().on(event, args)', root["rust"])
        self.assertNotIn('NotesMsg::',root["rust"])
        self.assertNotIn('as_str().unwrap_or_default().to_string() == 2',root["rust"])
        self.assertIn('font-bold',root["rust"])

    def test_local_model_without_store(self):
        import linked_store
        src = self.source("local", """
widget App {
    model { var count int = 0 }
    msg { Step }
    on { .Step -> { .count = .count + 1 } }
    view { text .count }
}
""")
        doc = emit_surface(self.tool, self.tmp/"local.json", [src], "App",
                           static=True, independent=True)
        root = doc["widgets"]["App"]["static_root"]
        self.assertIsNone(root["store"])
        self.assertIsNone(doc["native_front"]["snapshot"])
        pkg = {"abi":"ac.static/1", "build":{"profile":"release"},
               "root_component":{"name":"App"},
               "source_sha256":doc["inputs"][str(src.resolve())],
               "entries":[{"kind":"handler", "msg":"Step", "payload":[]}],
               "cells":[{"name":"count", "type":"int", "width":4}]}
        code = linked_store.assemble(doc, self.tmp, pkg)
        self.assertIn('__ac_dispatch("Step", &[])', code)
        self.assertIn('self.__ac.0.borrow_mut().on(event, args)', code)
        self.assertNotIn("self.store.", code)
        self.assertNotIn("struct None", code)
        doc["native_front"]["store"] = "unexpected"
        with self.assertRaisesRegex(ValueError, "unexpected Store"):
            linked_store.assemble(doc, self.tmp, pkg)

    def test_duplicate_root_rejected(self):
        a,b = [self.source(k, 'widget App { view { text "x" } }') for k in ("a","b")]
        dst = self.tmp/"bad.json"
        result = subprocess.run([self.tool, dst, a,b], capture_output=True, timeout=5)
        self.assertNotEqual(result.returncode, 0)
        self.assertIn(b"duplicate widget", result.stderr)
        self.assertFalse(dst.exists())

    @unittest.skipUnless(os.environ.get("AC_BRIDGE_BIN"), "set AC_BRIDGE_BIN")
    def test_service(self):
        service = self.source("notes", '''
store Notes {
    msg { Select(str, int) }
    model { var active str = "" }
    on { .Select(label, n) -> { .active = label } }
}
''')
        app = self.source("app", '''
use notes: Notes
widget App {
    msg { Choose(str, int) }
    model { var label str = "" }
    view { text .label }
    on {
        .Choose(text, idx) -> {
            store.Select(text, idx)
            .label = .store.active
        }
    }
}
''')
        code = compile_root(self.tool, Path(os.environ["AC_BRIDGE_BIN"]), self.tmp, [app,service])
        self.assertIn("ac_store_event_0", code)
        self.assertIn("root.label=root.store.active.clone()", code)
        self.assertEqual(json.loads((self.tmp/"events.json").read_bytes())["handlers"], [[0,1]])
        self.assertGreater((self.tmp/"events.obj").stat().st_size, 0)
        bad = self.source("invalid", app.read_text().replace(".label = .store.active",'.label = "lost"'))
        dst = self.tmp/"reject.json"
        r = subprocess.run([self.tool,dst,bad,service],capture_output=True,timeout=5,
                           env=dict(os.environ, AC_STORE_ROOT="App"))
        self.assertNotEqual(r.returncode,0)
        self.assertFalse(dst.exists())


    @unittest.skipUnless(os.environ.get("AC_BRIDGE_BIN"), "set AC_BRIDGE_BIN")
    def test_explicit_interop_keeps_native_arms_atomic(self):
        service = self.source("notes", '''
store Notes {
    msg { Select(str) }
    model { var active str = "" }
    on { .Select(label) -> { .active = label } }
}
''')
        app = self.source("app", '''
use notes: Notes
widget App {
    msg { Choose(str), Reset, Reserved }
    model { var label str = "" }
    view { text .label }
    on {
        .Reset -> {
            store.Select("other")
            .label = "reset"
        }
        .Choose(text) -> { store.Select(text) }
    }
}
''')
        code = compile_root(self.tool, Path(os.environ["AC_BRIDGE_BIN"]), self.tmp,
                            [app, service], allow_native=True)
        root = json.loads((self.tmp/"surface.json").read_bytes())["widgets"]["App"]["store_root"]
        self.assertEqual(root["events"], ["Choose"])
        self.assertEqual(root["program"]["imports"], 1)
        self.assertEqual(set(root["native_handlers"]), {"Reset", "Reserved"})
        self.assertIn("AppMsg::Reset =>", code)
        self.assertIn('"reset"', code)
        self.assertNotIn("ac_store_op_1(", code)


if __name__ == "__main__":
    unittest.main()

import unittest

from editor_service import adapter, catalog, imports
from emit_root import generate
from test_emit_root import api_receipt


def editor_receipt():
    r = api_receipt()
    r["host"]["table_abi"] = "ac.host.table/8"
    r["host_services"] = [
        dict(symbol="auto.widget.editor.view-snapshot.v1", sig="(str)->str",
             capability="widget.editor/1", suspend=False),
        dict(symbol="auto.widget.editor.reveal-range.v2", sig="(str,i32,i32,bool)->bool",
             capability="widget.editor/1", suspend=False),
    ]
    return r


class EditorTable(unittest.TestCase):
    def test_v10_editor_frame_prefix_and_extensions(self):
        import desktop_frames
        r = editor_receipt()
        for name, (_, sig, capability, suspend) in desktop_frames.catalog():
            r["host_services"].append(dict(symbol=name, sig=sig, capability=capability, suspend=suspend))
        with self.assertRaises(ValueError):
            generate(r)
        r["host"]["table_abi"] = "ac.host.table/10"
        self.assertEqual(imports(r), (10, 104, [49, 62] + list(range(66, 104))))
        src = adapter(r)
        self.assertEqual(src.count("crate::__ac_desktop_ops::"), 38)
        self.assertIn("75 => 6,", src)
        self.assertIn("88 => 5,", src)
        self.assertIn("coordinate(&a[2])?", src)
        self.assertIn("frame_begin_ms() as u64", src)
        self.assertIn("extra[1] }", src)

    def test_merged_routes_require_checked_json_imports(self):
        r = editor_receipt()
        self.assertNotIn("desktop_api::", adapter(r))
        r["host_services"].extend([
            dict(symbol="auto.http.get-json.v1", sig="(str)->json", capability="http.client", suspend=True),
            dict(symbol="auto.http.post-json.v1", sig="(str,str)->str", capability="http.client", suspend=True)])
        self.assertEqual(imports(r), (8, 64, [1, 3, 49, 62]))
        self.assertIn("crate::desktop_api::dispatch", adapter(r))
        r["host_services"][-1].update(suspend=False)
        with self.assertRaises(ValueError):
            generate(r)

    def test_process_exit_requires_explicit_import_and_abi(self):
        r = editor_receipt()
        self.assertNotIn("std::process::exit", adapter(r))
        r["host_services"] = [dict(symbol="auto.widget.process.exit.v1", sig="(i32)->unit",
                                   capability="widget.host/1", suspend=False)]
        r["host"]["table_abi"] = "ac.host.table/1"
        with self.assertRaises(ValueError):
            generate(r)
        r["host"]["table_abi"] = "ac.host.table/7"
        self.assertIn("47 => std::process::exit", adapter(r))

    def test_text_only_context_must_not_own_rows(self):
        r = editor_receipt()
        r["context_exports"] = ["ac_rt_text_context_" + op for op in ("enter", "leave", "drop")]
        with self.assertRaises(ValueError):
            generate(r)
        r["cells"][0] = dict(name="title", type="Str", width=16, field_entry="acmod.field.0.v1")
        source = generate(r)
        self.assertIn("ac_rt_text_context_drop", source)
        self.assertNotIn("ac_rt_context_enter", source)

    def test_import_subset(self):
        r = editor_receipt()
        self.assertEqual(imports(r), (8, 64, [49, 62]))
        self.assertIn("matches!(id, 49 | 62)", adapter(r))
        self.assertIn("crate::editor_host::bind", generate(r))
        self.assertEqual(len(dict(catalog())), 30)
        r["entries"].pop()
        self.assertNotIn('root.on("Init"', generate(r))

    def test_dialog_requires_later_abi(self):
        r = editor_receipt()
        r["host_services"].append(dict(symbol="auto.widget.dialog.open.v1", sig="(str)->str",
                                      capability="widget.host/1", suspend=False))
        with self.assertRaises(ValueError):
            generate(r)
        r["host"]["table_abi"] = "ac.host.table/9"
        self.assertEqual(imports(r), (9, 66, [49, 62, 64]))

    def test_unknown_and_malformed_are_rejected(self):
        for change in [dict(symbol="auto.widget.invalid"), dict(suspend=True),
                       dict(capability="widget.host/1"), dict(sig="(i32)->str")]:
            r = editor_receipt()
            r["host_services"][0].update(change)
            with self.assertRaises(ValueError):
                generate(r)
        r = editor_receipt()
        r["host_services"].append(r["host_services"][0])
        with self.assertRaises(ValueError):
            generate(r)

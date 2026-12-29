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

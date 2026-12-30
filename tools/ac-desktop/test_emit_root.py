"""Static guest emission must reject unsafe or unsupported call frames."""
import os
from pathlib import Path
import subprocess
import tempfile
import unittest

from emit_root import generate
from test_static_bindings import receipt


def api_receipt():
    schema = receipt()
    schema["host"] = {"table_abi": "ac.host.table/1", "bind_entry": "acmod.host.bind.v1"}
    schema["host_services"] = [{"symbol": "auto.http.get-json.v1"}]
    schema["cells"][0] = dict(
        name="rows", type="[]Item", width=16, field_entry="acmod.field.10.v1",
        element_entry="acmod.list.10.elem.v1",
        elements=dict(kind="record", record_size=24, fields=[
            dict(name="number", kind="scalar", type="int", width=4, offset=0),
            dict(name="title", kind="str", type="str", width=0, offset=8),
        ]))
    for i, (row, message) in enumerate(zip(schema["entries"], [None, "Changed", "Init"])):
        row.update(ordinal=i, symbol=f"acmod.call.{i}.v1", thunk=None, msg=message)
    return schema


class ApplicationRoot(unittest.TestCase):
    @unittest.skipUnless(os.getenv("AC_SERDE_JSON_RLIB"), "set AC_SERDE_JSON_RLIB for x64")
    def test_list_images_against_native_accessors(self):
        schema = api_receipt()
        del schema["host"], schema["host_services"]
        rlib = Path(os.environ["AC_SERDE_JSON_RLIB"]).resolve(strict=True)
        tests = Path(__file__).with_name("test_list_images.rs").read_text(encoding="utf8")
        with tempfile.TemporaryDirectory() as tmp:
            src, exe = Path(tmp) / "root.rs", Path(tmp) / "list-images.exe"
            src.write_text(generate(schema) + "\n" + tests, encoding="utf8")
            subprocess.run(["rustc", "--edition=2021", "--test", "-Copt-level=s", "-Awarnings",
                            "-Clinker=rust-lld.exe", f"-Ldependency={rlib.parent}",
                            "--extern", f"serde_json={rlib}", src, "-o", exe],
                           check=True, cwd=tmp)
            subprocess.run([exe], check=True, cwd=tmp)

    def test_record_field_uses_serialized_export_and_checked_payload(self):
        schema = api_receipt()
        cell = schema["cells"][0]
        record = dict(cell.pop("elements"), type="Item")
        del cell["element_entry"]
        cell.update(type="Item", width=24, record=record, record_entry="acmod.record.10.v1")
        event = schema["entries"][1]
        event.update(payload=["Item"], record_param=record["fields"])
        src = generate(schema)
        self.assertIn('link_name="acmod.record.10.v1"', src)
        self.assertNotIn('link_name="acmod.field.10.v1"', src)
        self.assertIn('Kind::Record(24,', src)
        self.assertIn('Wire::Struct(&[("number",Wire::Int),("title",Wire::Text)])', src)
        cell["record_entry"] = "acmod.record.12.v1"
        with self.assertRaisesRegex(ValueError, "record cell"):
            generate(schema)

    def test_nested_state_and_input_keep_the_same_declaration_order(self):
        schema = api_receipt()
        cell = schema["cells"][0]
        record = dict(cell.pop("elements"), type="Profile", record_size=40)
        del cell["element_entry"]
        cell.update(type="Profile", width=40, record=record, record_entry="acmod.record.10.v1")
        number, title = record["fields"]
        fields = [dict(number, name="id"), dict(title, name="left.label"),
                  dict(number, name="left.flags.value", offset=20),
                  dict(title, name="right.label", offset=24)]
        record["fields"] = fields
        schema["entries"][1].update(payload=["Profile"], record_param=fields)
        src = generate(schema)
        self.assertIn('("left",Member::Nested(&[("label",Member::Text),'
                      '("flags",Member::Nested(&[("value",Member::Integer(20))]))]))', src)
        self.assertIn('("left",Wire::Struct(&[("label",Wire::Text),'
                      '("flags",Wire::Struct(&[("value",Wire::Int)]))]))', src)
        self.assertNotIn('link_name="acmod.field.10.v1"', src)
        fields[2]["offset"] = 16  # overlaid with text storage
        with self.assertRaisesRegex(ValueError, "offset"):
            generate(schema)

    def test_record_paths_refuse_collisions_gaps_and_reordered_text(self):
        schema = api_receipt()
        event = schema["entries"][1]
        for paths in [("x", "x.a"), ("x.a", "x"), ("x.a", "x.a"),
                      ("x.a", "y", "x.b"), ("x..a",), (".a",),
                      (".".join(["x"] * 65),)]:
            event.update(payload=["Profile"], record_param=[
                dict(name=key, kind="str", type="str", width=0) for key in paths])
            with self.subTest(paths=paths), self.assertRaises(ValueError):
                generate(schema)

    def test_record_payload_rejects_ambiguous_or_incompatible_frames(self):
        schema = api_receipt()
        event = schema["entries"][1]
        x = dict(name="value", kind="scalar", type="int", width=4)
        for fields in [[], [x, x], [dict(x, width=8)], [dict(x, type="char")]]:
            event.update(payload=["Item"], record_param=fields)
            with self.assertRaises(ValueError):
                generate(schema)
        event.update(record_param=[x], payload=["str"])
        with self.assertRaises(ValueError):
            generate(schema)

    def test_record_payload_encodes_typed_lists(self):
        schema = api_receipt()
        event = schema["entries"][1]
        fields = schema["cells"][0]["elements"]["fields"]
        event.update(payload=["Page"], record_param=[
            dict(name="rows", kind="list", elem_kind="record", elem_fields=fields),
            dict(name="labels", kind="list", elem_kind="str", elem_type="str", elem_width=0)])
        src = generate(schema)
        self.assertIn('Wire::List(&Wire::Struct', src)
        self.assertIn('Wire::List(&Wire::Text)', src)
        self.assertIn('wire.as_ptr() as i64', src)

    def test_unbound_root_preserves_init_and_abi_checks(self):
        schema = api_receipt()
        del schema["host"]
        del schema["host_services"]
        source = generate(schema)
        self.assertNotIn("::bind(", source)
        self.assertIn("state_init(context.0)", source)
        self.assertIn('root.on("Init", &[])?;', source)
        schema["state"]["dirty_bytes"] = 0
        with self.assertRaisesRegex(ValueError, "bitmap"):
            generate(schema)

    def test_host_descriptors_must_be_consistent(self):
        schema = api_receipt()
        self.assertIn("crate::calendar_host::bind(context.0)?;", generate(schema))
        for key in ("host", "host_services"):
            schema = api_receipt()
            del schema[key]
            with self.assertRaisesRegex(ValueError, "host"):
                generate(schema)

    def test_optional_init_still_requires_complete_package(self):
        schema = api_receipt()
        schema["entries"].pop()
        source = generate(schema)
        self.assertIn("fn state_init(ptr:i64)", source)
        self.assertNotIn('root.on("Init", &[])?;', source)
        schema["absent_handlers"] = [dict(msg="Init", reason="lowering failed")]
        with self.assertRaisesRegex(ValueError, "omitted handlers"):
            generate(schema)

    def test_typed_frames(self):
        source = generate(api_receipt())
        self.assertIn("fn msg1(a0:i64,a1:i64,a2:i32)->i32", source)
        self.assertIn('("rows",field0,Kind::Rows(elem0,24,', source)
        self.assertIn('root.on("Init", &[])?;', source)
        self.assertIn("if size != 96", source)
        self.assertIn("const DIRTY_BYTES: usize = 1;", source)
        self.assertIn("fn state_dirty(ptr:i64,out:i64,cap:i32)->i32", source)
        self.assertIn("self.pending[i / 8]", source)

    def test_only_bound_store_adapters_enter_a_closed_desktop_host(self):
        schema = api_receipt()
        schema["entries"][1]["msg"] = "St_Edit"
        self.assertIn("fn msg1(", generate(schema))
        self.assertNotIn("fn msg1(", generate(schema, required_events={"Init"}))
        self.assertIn("fn msg1(", generate(schema, required_events={"Init", "St_Edit"}))
        with self.assertRaisesRegex(ValueError, "missing bound"):
            generate(schema, required_events={"St_Missing"})
        schema["entries"][1]["params"] = ["i64"]
        with self.assertRaisesRegex(ValueError, "frame mismatch"):
            generate(schema, required_events=set())

    def test_invalid_signatures_and_modules(self):
        for mutate in [
            lambda r: r.update(module="unsupported.dll"),
            lambda r: r["entries"][1].update(params=["i64"]),
            lambda r: r["entries"][2].update(msg="Changed"),
            lambda r: r["entries"][2].update(payload=["int"], params=["i64", "i32"]),
            lambda r: r["entries"][0].update(kind="other"),
            lambda r: r["entries"][1].update(msg="bad-name"),
            lambda r: r["entries"][0].update(thunk=1),
            lambda r: r["state"].update(release_entry="unrelated"),
            lambda r: r["state"].update(dirty_entry="unrelated"),
            lambda r: r["state"].update(dirty_bytes=True),
            lambda r: r["state"].update(dirty_bytes=2),
            lambda r: r.update(context_exports=[]),
            lambda r: r["host_services"][0].update(symbol="unknown"),
        ]:
            with self.subTest(mutate=mutate):
                schema = api_receipt()
                mutate(schema)
                with self.assertRaises(ValueError):
                    generate(schema)

    def test_optional_carrier_uses_element_zero_and_preserves_record_shape(self):
        schema = api_receipt()
        cell = schema["cells"][0]
        cell.update(type="?Item", optional=True)
        self.assertIn("Kind::Optional(elem0,Element::Record(24,", generate(schema))
        cell.update(type="?i32", elements=dict(kind="scalar", type="int", width=4,
                                               fields=[], offsets=[], record_size=0))
        self.assertIn("Kind::Optional(elem0,Element::Integer)", generate(schema))
        for ty, flag in [("?int", 1), ("?int", False), ("?bool", True),
                         ("[]int", True), ("?Item", True), ("??int", True)]:
            cell.update(type=ty, optional=flag)
            with self.subTest(ty=ty, flag=flag), self.assertRaises(ValueError):
                generate(schema)
        del cell["optional"]
        cell.update(type="?int")
        with self.assertRaisesRegex(ValueError, "optional carrier"):
            generate(schema)

    def test_nested_list_slots_require_a_collection_element_and_a_full_cell(self):
        schema = api_receipt()
        cell = schema["cells"][0]
        cell["type"] = "List<Item>"
        elem = cell["elements"]
        tags = elem["fields"][1]
        tags.update(name="tags", kind="list", type="list")
        self.assertIn('("tags",Member::List)', generate(schema))
        for change in [dict(width=16), dict(offset=12), dict(type="str")]:
            old = tags.copy()
            tags.update(change)
            with self.subTest(change=change), self.assertRaises(ValueError):
                generate(schema)
            tags.update(old)
        del cell["element_entry"]
        cell.update(type="Item", width=24, record=dict(cell.pop("elements"), type="Item"),
                    record_entry="acmod.record.10.v1")
        with self.assertRaisesRegex(ValueError, "list slot"):
            generate(schema)

    def test_invalid_aggregate(self):
        for mutate in [
            lambda c: c.update(element_entry="acmod.list.99.elem.v1"),
            lambda c: c["elements"].update(record_size=0),
            lambda c: c["elements"]["fields"][0].update(offset=23),
            lambda c: c["elements"]["fields"][1].update(name="number"),
            lambda c: c["elements"]["fields"][1].update(kind="list"),
        ]:
            with self.subTest(mutate=mutate):
                schema = api_receipt()
                mutate(schema["cells"][0])
                with self.assertRaises(ValueError):
                    generate(schema)

    def test_projection_requires_consistent_list_types(self):
        schema = api_receipt()
        cell = schema["cells"][0]
        cell.update(type="List", elements=dict(kind="dyn", type="dyn", width=16,
                                                record_size=0, fields=[], offsets=[]))
        self.assertIn("Kind::List(elem0,Element::Json)", generate(schema))
        cell.update(type="[]int")
        with self.assertRaises(ValueError):
            generate(schema)
        cell["elements"].update(kind="scalar", type="int", width=4)
        self.assertIn("Kind::List(elem0,Element::Integer)", generate(schema))
        cell["elements"]["width"] = 8
        with self.assertRaises(ValueError):
            generate(schema)

    def test_float_payload_uses_i32_carrier(self):
        schema = api_receipt()
        event = schema["entries"][1]
        event.update(payload=["float"], params=["i64", "i32"])
        self.assertIn("float_bits(&args[0])?", generate(schema))
        event["params"] = ["i64", "f32"]
        with self.assertRaises(ValueError):
            generate(schema)


if __name__ == "__main__":
    unittest.main()

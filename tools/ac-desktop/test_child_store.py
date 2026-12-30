import tempfile
from pathlib import Path
import unittest

from child_store import child_bridge
from linked_store import assemble, checked_handlers, navigation_metadata, projection, timer_metadata


class Children(unittest.TestCase):
    def test_absent_initialization_and_duplicates_are_errors(self):
        msg = dict(msg="Init", kind="handler")
        with self.assertRaisesRegex(ValueError, "Init"):
            checked_handlers(dict(absent_handlers=[dict(msg="Init", reason="unavailable")], entries=[]))
        with self.assertRaisesRegex(ValueError, "duplicate"):
            checked_handlers(dict(entries=[msg, msg]))

    def test_checked_interval_is_not_a_hidden_model_field(self):
        cells = [dict(name="interval", type="int", width=4)]
        names, code = timer_metadata({"tick_ms": 800}, {}, cells)
        self.assertEqual(names, {"interval"})
        self.assertIn("Some(800)", code)
        for period in [0, None, False, 1.5]:
            with self.assertRaises(ValueError):
                timer_metadata({"tick_ms": period}, {}, cells)
        self.assertEqual(timer_metadata({}, {"interval": "interval"}, cells), (set(), ""))

    enum = "pub enum UiStoreMsg {\n    Clear,\n    Find(String, i32),\n    Remove,\n}\n"
    source = "self.store.on(UiStoreMsg::Clear);\nself.store.on(UiStoreMsg::Find(key.clone(), n));"
    handlers = {"St_Clear": {"payload": []}, "St_Find": {"payload": ["str", "int"]}}

    def test_projection_has_no_native_update_and_attaches_owner(self):
        field, sync, code = child_bridge("UiStore", self.enum, self.source, self.handlers, {7: ("name", "String")})
        self.assertIn("__owner: Option<AcInstance>", field)
        self.assertIn("Some(self.__ac.clone())", sync)
        self.assertIn('root.on("St_Clear", &[])', code)
        self.assertIn('root.on("St_Find", &[serde_json::json!(x0),serde_json::json!(x1)])', code)
        self.assertIn("root.changes(owner.1, true)", code)
        self.assertIn('7 => { __ac_set_text(&mut self.name, value);', code)
        self.assertNotIn('root.state()', code)
        self.assertNotIn("Remove", code)

    def test_mirrors_and_children_use_receipt_order(self):
        cells = [{"name": key} for key in ("st_z", "a", "interval")]
        bindings = {"a": "a", "st_z": "store.z"}
        types = {"a": "String", "store.z": "Vec<serde_json::Value>"}
        code, child = projection(cells, bindings, types, True, "check();")
        self.assertIn("0 => { __ac_set_list(&mut self.store.z, value);", code)
        self.assertIn("1 => { __ac_set_text(&mut self.a, value);", code)
        self.assertIn("self.store.a.clone_from(&self.a)", code)
        self.assertIn("2 => { check();", code)
        self.assertEqual(child, {0: ("z", types["store.z"]), 1: ("a", "String")})

    def test_navigation_requires_typed_consumer(self):
        queue = dict(name="__age_p_hidden_navigation", type="List",
                     elements=dict(kind="str", type="str"))
        method = "fn __ac_navigation(&mut self, queue: Vec<String>)"
        self.assertIn("self.__ac_navigation(changes.navigation)", navigation_metadata(method, [queue])[1])
        with self.assertRaises(ValueError):
            navigation_metadata("", [queue])
        with self.assertRaises(ValueError):
            navigation_metadata(method, [dict(queue, type="int")])

    def test_bound_calls_include_only_referenced_store_events(self):
        events = {"Init"}
        child_bridge("UiStore", self.enum, self.source, self.handlers, {},
                     required_events=events)
        self.assertEqual(events, {"Init", "St_Find", "St_Clear"})

    def test_qualified_child_events_have_distinct_owners(self):
        calls = ("self.store.on(UiStoreMsg::Clear);\n"
                 "self.auth.on(OtherUiStoreMsg::Clear);\n"
                 "self.auth.on(UiStoreMsg::Clear);")
        handlers = {f"St_{kind}_Clear": {"payload": []}
                    for kind in ("UiStore", "OtherUiStore")}
        events = set()
        for store, root_alias in [("UiStore", "auth"), ("OtherUiStore", "store")]:
            _, attach, code = child_bridge(
                store, self.enum.replace("UiStore", store), calls, handlers,
                {5: ("name", "String")}, required_events=events,
                aliases={"store", "auth"}, root_alias=root_alias, qualified=True)
            self.assertEqual(attach, f"self.{root_alias}.__owner=Some(self.__ac.clone());")
            self.assertIn(f'root.on("St_{store}_Clear", &[])', code)
        self.assertEqual(events, set(handlers))
        with self.assertRaisesRegex(ValueError, "unresolved"):
            child_bridge("UiStore", self.enum, calls, handlers, {}, qualified=True)

    def test_multiple_stores_require_consistent_aliases_and_disjoint_cells(self):
        aliases = {"store": "AuthStore", "feed": "FeedStore"}
        root = dict(store="AuthStore", stores=aliases, events=[])
        face = dict(static_root=root, source="app", stores=aliases, fields={})
        schemas = {kind: dict(store=f"pub struct {kind} {{\n    pub count: i32,\n}}\n")
                   for kind in aliases.values()}
        front = dict(stores=schemas, store=None, snapshot=None)
        doc = dict(inputs={"app": "hash"}, widgets={"App": face}, native_front=front,
                   stores=schemas)
        pkg = dict(abi="ac.static/1", build=dict(profile="release"),
                   root_component=dict(name="App"), source_sha256="hash",
                   entries=[], cells=[{"name": "st_count"}])
        with self.assertRaisesRegex(ValueError, "ambiguous AC field"):
            assemble(doc, None, pkg)
        root["rust"] = ""
        front.update(children="", helpers="")
        for schema in schemas.values():
            schema["snapshot"] = ""
        pkg["cells"] = [{"name": "st_9_FeedStore_count"}, {"name": "st_9_AuthStore_count"}]
        with tempfile.TemporaryDirectory() as tmp:
            src = assemble(doc, Path(tmp), pkg)
        self.assertIn("0 => { __ac_set_int(&mut self.feed.count, value);", src)
        self.assertIn("1 => { __ac_set_int(&mut self.store.count, value);", src)
        self.assertEqual(src.count("fn __ac_set_int("), 1)
        self.assertIn("i32::try_from(v).ok()", src)
        self.assertNotIn("fn __ac_set_text(", src)
        face["stores"] = {"store": "AuthStore"}
        with self.assertRaisesRegex(ValueError, "inconsistent multi-Store"):
            assemble(doc, None, pkg)

    def test_child_record_requires_matching_declared_type(self):
        enum = "pub enum UiStoreMsg {\n    Change(Profile),\n}\n"
        call = "self.store.on(UiStoreMsg::Change(row));"
        frame = dict(payload=["Profile"], record_param=[
            dict(name="code", kind="scalar", type="int", width=4)])
        handler = {"St_Change": frame}
        _, _, code = child_bridge("UiStore", enum, call, handler, {})
        self.assertIn("Change(Profile)", code)
        for other in [dict(payload=["Profile"]), dict(frame, payload=["Wrong"])]:
            with self.assertRaisesRegex(ValueError, "invalid child event"):
                child_bridge("UiStore", enum, call, {"St_Change": other}, {})

    def test_no_child_uses_no_extra_pointer(self):
        self.assertEqual(child_bridge("UiStore", self.enum, "", {}, []), ("", "", ""))

    def test_unprojected_callbacks_are_rejected(self):
        for suffix in ["UiStoreMsg::NotBound", "self.store.name = v;",
                       "self.store.on(UiStoreMsg::Remove);"]:
            with self.assertRaises(ValueError):
                child_bridge("UiStore", self.enum, self.source + suffix, self.handlers, [])
        with self.assertRaises(ValueError):
            child_bridge("UiStore", self.enum, self.source,
                         {**self.handlers, "St_Find": {"payload": ["float"]}}, [])

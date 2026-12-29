import unittest

from child_store import child_bridge
from linked_store import checked_handlers, navigation_metadata, projection, timer_metadata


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
        self.assertIn('7 => { self.name = ', code)
        self.assertNotIn('root.state()', code)
        self.assertNotIn("Remove", code)

    def test_mirrors_and_children_use_receipt_order(self):
        cells = [{"name": key} for key in ("st_z", "a", "interval")]
        bindings = {"a": "a", "st_z": "store.z"}
        types = {"a": "String", "store.z": "Vec<serde_json::Value>"}
        code, child = projection(cells, bindings, types, True, "check();")
        self.assertIn("0 => { self.store.z = match value", code)
        self.assertIn("1 => { self.a = match value", code)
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

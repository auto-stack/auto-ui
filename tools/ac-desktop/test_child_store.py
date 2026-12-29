import unittest

from child_store import child_bridge
from linked_store import checked_handlers, timer_metadata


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
        field, sync, code = child_bridge("UiStore", self.enum, self.source, self.handlers, ["name"])
        self.assertIn("__owner: Option<AcInstance>", field)
        self.assertIn("Some(self.__ac.clone())", sync)
        self.assertIn('root.on("St_Clear", &[])', code)
        self.assertIn('root.on("St_Find", &[serde_json::json!(x0),serde_json::json!(x1)])', code)
        self.assertIn('remove("st_name")', code)
        self.assertNotIn("Remove", code)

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

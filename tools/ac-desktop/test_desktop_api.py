"""Fast source/contract regressions, without a compiler or a running editor."""
from hashlib import sha256
import unittest
from unittest.mock import Mock

from desktop_api import adapter, prepare


API = """
#[api(method = "GET", path = "/api/tree")]
pub fn tree(path str, depth int) str {}
#[api(method = "POST", path = "/api/sync_delete")]
pub fn sync_delete(path str, is_dir bool) bool {}
#[api(method = "GET", path = "/api/ws_root")]
pub fn ws_root() str {}
"""
NATIVE = """
pub mod api_impl {
pub fn tree(path: &str, depth: i64)  -> String { "}".into() }
pub fn sync_delete(path: &str, is_dir: bool)  -> bool { false }
pub fn ws_root()  -> String { String::new() }
}
"""


class DesktopApi(unittest.TestCase):
    def test_edit_arguments_and_wire_types(self):
        source = adapter(API, NATIVE)
        self.assertIn('uri.strip_prefix("auto:app:")', source)
        self.assertIn('(1, "/api/tree")', source)
        self.assertIn('value.rfind("&depth=")', source)
        self.assertIn('crate::api_impl::tree(field0, field1.parse::<i64>()', source)
        self.assertIn('serde_json::to_vec(&crate::api_impl::ws_root())', source)
        self.assertIn('(3, "/api/sync_delete")', source)
        self.assertIn('serde(deny_unknown_fields)', source)
        self.assertIn('crate::api_impl::sync_delete(&body.field0, body.field1)', source)
        self.assertIn('_ => Err(UNSUPPORTED)', source)

    def test_jade_value_input_and_record_output(self):
        api = """pub type KpCapabilitiesOut = { status: str }
#[api(method = "POST", path = "/api/knowledge-provider/1/capabilities")]
pub fn knowledge_provider_capabilities(cred any, version any) KpCapabilitiesOut {}
"""
        rust = """pub mod api_impl {
pub struct KpCapabilitiesOut { pub status: String }
pub fn knowledge_provider_capabilities(cred: serde_json::Value, version: serde_json::Value) -> KpCapabilitiesOut { unimplemented!() }
}
"""
        self.assertIn('field1: serde_json::Value', adapter(api, rust))
        with self.assertRaises(ValueError):
            adapter(api, rust.replace('pub struct', 'struct'))

    def test_no_route_silently_omitted(self):
        for source in ('', API + API, API.replace('GET', 'PUT'),
                       API.replace('/api/', '/external/'), API.replace('depth int', 'depth float'),
                       API.replace('depth int', 'path int'), API.replace('depth int', 'depth bool'),
                       API + '#[api(method = "DELETE", path = "/api/remove")]'):
            with self.subTest(source=source), self.assertRaises(ValueError):
                adapter(source, NATIVE)

    def test_signature_and_location(self):
        for source in (NATIVE.replace('i64', 'i32'), NATIVE.replace('path:', 'file:'),
                       NATIVE.replace('-> bool', '-> String'),
                       NATIVE.replace('pub mod api_impl {', 'pub mod api_impl {}'),
                       NATIVE + NATIVE):
            with self.subTest(source=source), self.assertRaises(ValueError):
                adapter(API, source)

    def test_receipt_exactly_once(self):
        api = Mock()
        api.read_bytes.return_value = API.encode()
        row = dict(key="back::api", source_sha256=sha256(API.encode()).hexdigest())
        self.assertEqual(prepare({"modules": [row]}, api, NATIVE), adapter(API, NATIVE))
        for rows in ([], [row, row], [dict(row, source_sha256="")]):
            with self.assertRaises(ValueError):
                prepare({"modules": rows}, api, NATIVE)

import json
from pathlib import Path
from tempfile import TemporaryDirectory
import unittest
import service_link as link


class Services(unittest.TestCase):
    def setUp(self):
        tmp = TemporaryDirectory()
        self.addCleanup(tmp.cleanup)
        self.back = Path(tmp.name)
        self.obj = self.back / "local.obj"
        self.obj.write_bytes(b"object")
        api = self.back / 'api.at'
        api.write_text('#[api(method = "POST", path = "/api/save")]\n'
                       'pub fn save(text str, count int) bool { return true }\n', 'utf8')
        self.api = api.read_text('utf8')
        self.meta = dict(abi="ac.services/2", target="x86_64-pc-windows-msvc",
                         object_sha256=link.digest(self.obj), modules={"back::api": link.digest(api)},
                         imports={"op.set": [3, 4], "op.Add": [2]},
                         functions={"api.save": [0, ["text", "count"]]})

    def verify(self, receipt=None):
        self.obj.with_suffix('.services.json').write_text(json.dumps(self.meta), 'utf8')
        return link.verify(self.obj, self.back, receipt)

    def test_async_api_is_explicit_and_uses_existing_dispatcher(self):
        self.meta["constants"] = []
        self.verify()
        plain, queued = self.back / "plain", self.back / "queued"
        original = link.stage(self.obj, self.back, plain)
        self.assertFalse((plain / "async_service.rs").exists())
        self.assertNotIn("async_service", original)
        modules = link.stage(self.obj, self.back, queued, async_services=True)
        self.assertEqual(modules, original + "pub use desktop_api::async_service;\n")
        self.assertEqual((queued / "async_service.rs").read_bytes(),
                         (link.HERE / "async_service.rs").read_bytes())
        hook = 'pub mod async_service { include!("async_service.rs"); }\n'
        routes = (queued / "service_routes.rs").read_text("utf8")
        self.assertIn(hook, routes)
        self.assertEqual(routes.replace(hook, ""), (plain / "service_routes.rs").read_text("utf8"))
        source = self.api.replace("/api/save", "/api/v1/save")
        calendar = link.routes(self.meta, source, True, async_services=True)
        self.assertEqual(calendar.replace(hook, ""), link.routes(self.meta, source, True))

    def test_build_and_host_select_the_same_routes(self):
        sample = self.api.replace("/api/save", "/api/v1/save")
        extra = self.api.replace("save", "other")
        names = lambda calendar: [r[2] for r in link.declared_routes(sample + extra, calendar)]
        self.assertEqual(names(True), ["save"])
        self.assertEqual(names(False), ["save", "other"])
        for bad in [sample + sample, "", self.api.replace("POST", "UNKNOWN")]:
            with self.assertRaises(ValueError):
                list(link.declared_routes(bad))

    def test_closed_imports_keep_aliases_overloads_and_errors(self):
        io = (link.HERE / "service_io.rs").read_text("utf8")
        vals = (link.HERE / "service_values.rs").read_text("utf8")
        source = link.closed_intrinsics(io, {"fs.read_text", "File.write_text"})
        disabled = '        #[cfg(test)]\n        ("'
        self.assertIn(disabled + 'http.get"', source)
        self.assertNotIn(disabled + 'File.read_text"', source)
        self.assertNotIn(disabled + 'File.write_text"', source)
        self.assertIn('_ => return Err(format!("unsupported AC service call', source)
        value = link.closed_intrinsics(vals, {"method.contains", "method.slice"})
        self.assertIn(disabled + 'op.Neg"', value)
        self.assertEqual(value.count('("method.contains", 2)'), 2)
        self.assertNotIn(disabled + 'method.contains"', value)
        self.assertNotIn(disabled + 'method.substr"', value)
        self.assertEqual(link.closed_intrinsics("unfamiliar", {}), "unfamiliar")

    def test_abi_width_matches_machine_calls(self):
        symbols = link.symbols(self.verify())
        self.assertIn('binding!(ac_service_op_set_v2, "op.set", a, b, c, d);', symbols)
        self.assertIn('binding!(ac_service_op_Add_v2, "op.Add", a, b);', symbols)
        self.assertIn('binding!(ac_service_abort_v2, "abort");', symbols)
        self.assertIn('binding!(ac_service_enter_v2, "enter", a);', symbols)

    def test_only_contract_routes_are_exposed(self):
        result = link.routes(self.verify(), self.api)
        self.assertIn('call_route(0, post_args(query, payload, &[("text", Param::Str), ("count", Param::Int)])?', result)
        self.assertIn('crate::service_runtime::invoke(id, args)', result)
        self.assertIn('unknown API parameter', result)
        self.assertNotIn('api_impl', result)
        with self.assertRaises(ValueError):
            link.routes(self.meta, self.api + self.api)
        with self.assertRaises(ValueError):
            link.routes(self.meta, self.api.replace('count int', 'n int'))

    def test_post_routes_share_one_strict_decoder(self):
        api = self.api + self.api.replace("save", "other")
        self.meta['functions']['api.other'] = [1, ["text", "count"]]
        src = link.routes(self.verify(), api)
        self.assertEqual(src.count("fn post_args("), 1)
        self.assertEqual(src.count("fn call_route("), 1)
        self.assertEqual(src.count("crate::service_runtime::invoke("), 1)
        self.assertIn('(3, "/api/other") => call_route(1, post_args(', src)
        with self.assertRaisesRegex(ValueError, "unsupported POST field"):
            link.routes(self.meta, self.api.replace("text str", "text bytes"))
        self.meta['functions']['api.save'] = [0, ["text", "text"]]
        with self.assertRaisesRegex(ValueError, "invalid API signature"):
            link.routes(self.meta, self.api.replace("count int", "text int"))

    def test_unknown_abi_and_mismatched_arity(self):
        for calls in ({"bad.op": [1]}, {"op.Add": [3]}, {"op.set": []}):
            self.meta["imports"] = calls
            with self.assertRaises(ValueError):
                self.verify()

    def test_stale_import(self):
        with self.assertRaises(ValueError):
            self.verify(dict(modules=[dict(key="back::api", source_sha256="old")]))

    def test_wrong_object(self):
        self.obj.write_bytes(b"different")
        with self.assertRaises(ValueError):
            self.verify()

    def test_module_added_since_build(self):
        (self.back / 'extra.at').touch()
        with self.assertRaises(ValueError):
            self.verify()

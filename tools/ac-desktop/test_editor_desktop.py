"""Check the source boundary between Auto packages and generated Rust hosts."""
from pathlib import Path
import json
import subprocess
import tempfile
import unittest

import rust_sidecar
import service_link
from editor_desktop import digest, stage, stage_native_modules


class EditorInputs(unittest.TestCase):
    def setUp(self):
        temp = tempfile.TemporaryDirectory()
        self.addCleanup(temp.cleanup)
        self.root = Path(temp.name)
        self.app = self.root / "auto-jade"
        self.out = self.root / "build"
        (self.root / "auto-lang/packages/blueprints").mkdir(parents=True)
        (self.app / "src/back/jade_windows").mkdir(parents=True)
        self.pac = self.app / "pac.at"
        self.pac.write_text(
            '// rust_sidecar { modules: ["unused:unused.rs"] }\n'
            'rust_sidecar {\n    modules: ["jade_windows:src/back/jade_windows/engine.rs"]\n}\n',
            encoding="utf8")
        self.engine = self.app / "src/back/jade_windows/engine.rs"
        self.engine.write_bytes(b"pub fn write() {}\n")
        self.engine.with_name("extra.rs").write_bytes(b"// not a declared module")
        subprocess.run(["git", "init", "-q"], cwd=self.root, check=True)
        subprocess.run(["git", "-c", "core.autocrlf=false", "add", "auto-jade"], cwd=self.root, check=True)
        self.engine.with_name("temp.rs").write_bytes(b"// untracked")

    def test_declared_module_staged_and_fingerprinted(self):
        project, inputs = stage(self.root, self.out / "inputs", "jade")
        entry = "src/back/jade_windows/engine.rs"
        self.assertEqual(set(inputs), {"auto-jade/pac.at", "auto-jade/" + entry})
        self.assertEqual(inputs["auto-jade/" + entry], digest(self.engine))
        self.assertEqual((project / entry).read_bytes(), self.engine.read_bytes())
        generated = project / "generated/src/jade_windows.rs"
        generated.parent.mkdir(parents=True)
        generated.write_bytes(self.engine.read_bytes())
        stage_native_modules(project, self.out)
        self.assertEqual((self.out / "jade_windows.rs").read_bytes(), self.engine.read_bytes())
        self.engine.write_bytes(b"pub fn other() {}\n")
        self.assertNotEqual(inputs["auto-jade/" + entry], digest(self.engine))
        generated.write_bytes(b"// unexpected replacement")
        with self.assertRaisesRegex(ValueError, "generated sidecar changed"):
            stage_native_modules(project, self.out)

    def test_undeclared_rust_files_are_not_inputs(self):
        self.pac.write_text('opens: ".rs,.txt"\n', encoding="utf8")
        _, inputs = stage(self.root, self.out / "inputs", "jade")
        self.assertEqual(set(inputs), {"auto-jade/pac.at"})

    def test_reject_untracked_and_outside_paths(self):
        for path in ("src/back/jade_windows/temp.rs", "missing.rs", "../outside.rs",
                     "C:/outside.rs", r"..\outside.rs", "/outside.rs", "src/back/not-rust.at"):
            with self.subTest(path=path):
                self.pac.write_text("rust_sidecar: { modules: " + json.dumps(["engine:" + path]) + " }")
                with self.assertRaisesRegex(ValueError, "sidecar"):
                    stage(self.root, self.out / "inputs", "jade")

    def sample_service(self):
        # Exercise an unrelated module so the binding cannot depend on an app name.
        back = self.app / 'src/back'
        self.pac.write_text('rust_sidecar { modules: ["writer:src/back/writer/engine.rs"] }')
        api = back / 'api.at'
        api.write_text('#[api(method = "POST", path = "/api/save")]\n'
                       'pub fn save(text str) str { return text }\n', 'utf8')
        engine = back / 'writer/engine.rs'
        engine.parent.mkdir()
        engine.write_text('//! Keep inner documentation.\npub fn write(a: &str, b: &str, c: &str, '
                          'd: &str) -> String { a.to_owned() }\n', 'utf8')
        abi = engine.with_name('mod.at')
        abi.write_text('// public module\npub fn write(a str, b str, c str, d str) str;\n'
                       'pub fn unused() str;\n', 'utf8')
        subprocess.run(["git", "-c", "core.autocrlf=false", "add", "auto-jade"],
                       cwd=self.root, check=True)
        obj = self.root / 'back.obj'
        obj.write_bytes(b'object')
        self.meta = dict(abi='ac.services/2', target='x86_64-pc-windows-msvc',
                         object_sha256=digest(obj), modules={'back::api': digest(api)},
                         imports={'writer.write': [4]}, constants=[],
                         functions={'api.save': [0, ['text']]})
        obj.with_suffix('.services.json').write_text(json.dumps(self.meta), 'utf8')
        return obj, back, engine, abi

    def test_static_service_binds_only_declared_used_exports(self):
        obj, back, engine, abi = self.sample_service()
        self.assertEqual(rust_sidecar.service_modules(back), {'writer': (engine, abi)})
        modules = service_link.stage(obj, back, self.out)
        self.assertIn('pub(crate) mod writer;', modules)
        self.assertEqual((self.out / 'ac_sidecars/writer.rs').read_bytes(), engine.read_bytes())
        symbols = (self.out / 'service_symbols.rs').read_text('utf8')
        self.assertIn('binding!(ac_service_writer_write_v2, "writer.write", a, b, c, d);', symbols)
        io = (self.out / 'service_io.rs').read_text('utf8')
        self.assertIn('("writer.write", [a, b, c, d]) => Value::String('
                      'crate::ac_sidecars::writer::write(text(a)?, text(b)?, text(c)?, text(d)?))', io)
        self.assertNotIn('writer.unused', io + symbols)

    def test_static_service_requires_matching_import_and_signature(self):
        obj, back, engine, abi = self.sample_service()
        for calls in ({'writer.private': [4]}, {'writer.write': [3]}, {'other.write': [4]}):
            self.meta['imports'] = calls
            obj.with_suffix('.services.json').write_text(json.dumps(self.meta), 'utf8')
            with self.assertRaisesRegex(ValueError, 'unsupported service intrinsic'):
                service_link.verify(obj, back)
        for decl in ('pub fn write(a int) str;', 'fn write(a str) str;', 'pub fn write() str',
                     'pub fn write(a str, b str, c str, d str, e str, f str) str;'):
            abi.write_text(decl, 'utf8')
            with self.assertRaisesRegex(ValueError, 'sidecar'):
                rust_sidecar.text_imports('writer', abi)
        self.meta['imports'] = {'writer.write': [4.0]}
        obj.with_suffix('.services.json').write_text(json.dumps(self.meta), 'utf8')
        abi.write_text('pub fn write(a str, b str, c str, d str) str;', 'utf8')
        with self.assertRaisesRegex(ValueError, 'unsupported service intrinsic'):
            service_link.verify(obj, back)
        abi.unlink()
        with self.assertRaisesRegex(ValueError, 'tracked file'):
            service_link.verify(obj, back)

    def test_multiline_declarations_and_other_fields(self):
        self.pac.write_text('rust_sidecar {\n deps: ["utils:1"]\n modules: [\n'
                            '"first:src/back/glue.rs", // before second\n'
                            '"second:src/back/sub/other.rs",\n ]\n}\n', encoding="utf8")
        self.assertEqual(rust_sidecar.sidecars(self.pac),
                         {"first": "src/back/glue.rs", "second": "src/back/sub/other.rs"})


if __name__ == "__main__":
    unittest.main()

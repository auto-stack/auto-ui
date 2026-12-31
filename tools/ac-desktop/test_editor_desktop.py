"""Check the source boundary between Auto packages and generated Rust hosts."""
from pathlib import Path
import json
import subprocess
import tempfile
import unittest

from editor_desktop import digest, sidecars, stage, stage_native_modules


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
        subprocess.run(["git", "add", "auto-jade"], cwd=self.root, check=True)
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

    def test_multiline_declarations_and_other_fields(self):
        self.pac.write_text('rust_sidecar {\n deps: ["utils:1"]\n modules: [\n'
                            '"first:src/back/glue.rs", // before second\n'
                            '"second:src/back/sub/other.rs",\n ]\n}\n', encoding="utf8")
        self.assertEqual(sidecars(self.pac),
                         {"first": "src/back/glue.rs", "second": "src/back/sub/other.rs"})


if __name__ == "__main__":
    unittest.main()

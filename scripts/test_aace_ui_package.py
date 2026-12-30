"""Offline dependency and launcher checks. No compiler, desktop or input needed."""
from hashlib import sha256
import json
import os
from pathlib import Path
import shutil
import sys
from tempfile import TemporaryDirectory
from types import SimpleNamespace
import unittest

from aace_ui_package import MANIFEST, OFFICIAL, official_themes, resolve_themes
from test_aace_click import command

UI = Path(__file__).resolve().parents[1]
LANG = Path(os.environ.get("AUTO_LANG_ROOT", UI.parent / "auto-lang"))
sys.path.insert(0, str(LANG / "scripts"))
from aace_ui import Node


def import_tree(source, names):
    """The use declaration projection reads just these generated AST roles."""
    contents = ("use themes.themes: " + ", ".join(names) if names else "").encode()
    source.write_bytes(contents)
    root = Node("_", "program", 0, len(contents), contents)
    if names:
        item = Node("_", "item", 0, len(contents), contents)
        root.children.append(item)
        decl = Node("_", "age-use-module-item", 0, len(contents), contents)
        item.children.append(decl)
        offset = 0
        for role, name in [("module", "themes"), ("name", "themes"),
                           *(("import", s) for s in names)]:
            start = contents.index(name.encode(), offset)
            offset = start + len(name.encode())
            decl.children.append(Node(role, "ident", start, offset, contents))
    return root


class ThemePackage(unittest.TestCase):
    def setUp(self):
        tmp = TemporaryDirectory()
        self.addCleanup(tmp.cleanup)
        base = Path(tmp.name)
        self.package = base / "副本 with spaces"
        self.package.mkdir()
        for name in (MANIFEST, "pac.at", "themes.at"):
            shutil.copyfile(OFFICIAL / name, self.package / name)
        self.manifest = self.package / MANIFEST
        self.doc = json.loads(self.manifest.read_bytes())
        self.pac = base / "consumer/pac.at"
        self.source = self.pac.parent / "src/front/widget.at"
        self.source.parent.mkdir(parents=True)
        self.dep = 'dep "themes" { path: "../副本 with spaces" }'
        self.pac.write_text(self.dep, encoding="utf-8")
        self.root = import_tree(self.source, ["Auto", "Solarized"])

    def resolve(self):
        return resolve_themes(self.source, self.root)

    def save_manifest(self):
        self.manifest.write_text(json.dumps(self.doc), encoding="utf-8")

    def test_snapshot_matches_official_and_metadata_order_is_irrelevant(self):
        self.doc["files"].reverse()
        self.doc["families"].reverse()
        self.doc["families"][0]["modes"].reverse()
        self.save_manifest()
        result = self.resolve()
        expected = official_themes()
        self.assertEqual(result["imports"], ["Auto", "Solarized"])
        self.assertEqual(Path(result["path"]), (self.package / "themes.at").resolve())
        self.assertEqual(result["pac_sha256"], sha256(self.pac.read_bytes()).hexdigest())
        self.assertNotEqual(result["manifest_sha256"], expected["manifest_sha256"])
        for key in ("identity_digest", "content_digest", "sha256", "backgrounds"):
            self.assertEqual(result[key], expected[key])
        self.assertEqual(len({rgb for pair in result["backgrounds"].values()
                              for rgb in pair.values()}), 4)

    def test_aliased_dependency_and_comments(self):
        self.pac.write_text('# ' + self.dep + '\ndep skin {\npath: "../副本 with spaces"\n}\n',
                            encoding="utf-8")
        self.assertEqual(Path(self.resolve()["path"]).parent, self.package.resolve())

    def test_missing_dependency_no_fallback(self):
        self.pac.write_text('# ' + self.dep, encoding="utf-8")
        with self.assertRaisesRegex(ValueError, "requires a pac.at"):
            self.resolve()
        self.root = import_tree(self.source, [])
        self.assertEqual(self.resolve()["imports"], [])

    def test_missing_and_ambiguous_paths(self):
        self.pac.write_text('dep themes { path: "missing" }', encoding="utf-8")
        with self.assertRaises(FileNotFoundError):
            self.resolve()
        self.pac.write_text(self.dep + "\n" + self.dep, encoding="utf-8")
        with self.assertRaisesRegex(ValueError, "ambiguous"):
            self.resolve()

    def test_unknown_and_repeated_imports(self):
        for names in (["NoSuchTheme"], ["Auto", "Auto"]):
            self.root = import_tree(self.source, names)
            with self.assertRaisesRegex(ValueError, "theme import"):
                self.resolve()

    def test_stale_source(self):
        self.source.write_bytes(b"")
        with self.assertRaisesRegex(ValueError, "different source"):
            self.resolve()

    def test_file_list_and_owner(self):
        self.doc["owner"] = "unexpected"
        self.save_manifest()
        with self.assertRaisesRegex(ValueError, "owner"):
            self.resolve()
        self.doc["owner"] = "auto-ui"
        self.doc["files"][0]["path"] = "../pac.at"
        self.save_manifest()
        with self.assertRaisesRegex(ValueError, "file list"):
            self.resolve()

    def test_tamper_and_rehash_still_rejected(self):
        path = self.package / "themes.at"
        data = path.read_bytes()
        self.assertIn(b"background:", data)
        data = data.replace(b"background:", b"background: ", 1)
        path.write_bytes(data)
        with self.assertRaisesRegex(ValueError, "sha256 mismatch"):
            self.resolve()
        entry = next(f for f in self.doc["files"] if f["path"] == path.name)
        entry["sha256"] = sha256(data).hexdigest()
        self.save_manifest()
        with self.assertRaisesRegex(ValueError, "differs from the official"):
            self.resolve()

    def test_default_changes_package_identity(self):
        self.doc["families"][0]["default"] = "dark"
        self.save_manifest()
        with self.assertRaisesRegex(ValueError, "differs from the official"):
            self.resolve()


class ClickCommand(unittest.TestCase):
    def test_native(self):
        exe = Path("native app.exe")
        out = Path("new output")
        self.assertEqual(command(SimpleNamespace(native=exe), out),
                         [exe, "--evidence", out / "window.json", "--hold-ms", "0"])

    def test_aav(self):
        args = SimpleNamespace(native=None, aav="vm", host="window", lang="lang", source="src")
        cmd = command(args, Path("result"))
        self.assertEqual(cmd[0], sys.executable)
        self.assertEqual(cmd[cmd.index("--aav") + 1], "vm")
        self.assertEqual(cmd[cmd.index("--host") + 1], "window")


if __name__ == "__main__":
    unittest.main()

import unittest
from pathlib import Path
from types import SimpleNamespace
from static_editor import package_args
from linked_store import focus_metadata, store_projection


class StaticEditors(unittest.TestCase):
    def test_store_mirrors_must_match_the_complete_root_model(self):
        fields = "    pub tab: i32,\n    pub key: String,\n    pub open: bool,"
        model = {"key": "String", "open": "bool"}
        cells = [{"name": k} for k in ["st_tab", "key", "open"]]
        names, mirrors = store_projection(fields, model, cells)
        self.assertEqual(names, {"tab"})
        self.assertIn("self.store.key.clone_from(&self.key);", mirrors)
        self.assertEqual(store_projection(fields, model, cells + [
            {"name": "st_key"}, {"name": "st_open"}]), ({"tab", "key", "open"}, ""))
        for bad in (fields.replace("bool", "String"), fields.splitlines()[0],
                    fields + "\n    pub other: i32,", "\n".join(reversed(fields.splitlines()))):
            with self.assertRaises(ValueError):
                store_projection(bad, model, cells[1:] if bad == fields.splitlines()[0] else cells)

    def test_only_text_queues_with_a_focus_consumer_are_accepted(self):
        key = "__age_p_hidden_focus"
        cell = dict(name=key, type="List", elements=dict(kind="str", type="str"))
        rust = "fn take_focus_request(&mut self) { self.__focus_request.take() }"
        names, code = focus_metadata(rust, [cell])
        self.assertEqual(names, {key})
        self.assertIn("self.__focus_request = Some(target)", code)
        self.assertEqual(focus_metadata(rust, []), (set(), ""))
        with self.assertRaises(ValueError):
            focus_metadata("", [cell])
        with self.assertRaises(ValueError):
            focus_metadata(rust, [dict(cell, elements=dict(kind="dyn", type="dyn"))])

    def command(self, name):
        opts = SimpleNamespace(out=Path("build"), app=name, ac_native=Path("ac-native"),
                               support_dir=Path("runtime"))
        project = opts.out/"inputs"/("auto-edit/specs/auto-edit" if name == "edit" else "auto-jade")
        args = package_args(opts, project, "1.2.3")
        self.assertEqual(args[2], str(project/"src/front"))
        self.assertEqual(args[args.index("--entry") + 1], "app::app")
        self.assertEqual(args[args.index("--version") + 1], "1.2.3")
        self.assertIn("--static", args)
        self.assertIn("--release", args)
        self.assertEqual(args.count("--support-lib"), 2)
        self.assertEqual(args[args.index("--back-api") + 1], str(project/"src/back/api.at"))
        packages = dict(args[i + 1].split("=", 1) for i, opt in enumerate(args) if opt == "--package")
        self.assertTrue(all(Path(p).is_relative_to(opts.out/"inputs") for p in packages.values()))
        return args, set(packages)

    def test_edit_compiles_against_staged_controls(self):
        args, names = self.command("edit")
        self.assertEqual(names, {"file_dialog", "command_palette", "pagination", "bps.navigation.filetree"})
        self.assertNotIn("--theme", args)

    def test_jade_includes_staged_theme(self):
        args, names = self.command("jade")
        self.assertEqual(names, {"bps.navigation.filetree"})
        self.assertEqual(args[args.index("--theme")+1], str(Path("build/inputs/auto-jade/vendor/themes/themes.at")))

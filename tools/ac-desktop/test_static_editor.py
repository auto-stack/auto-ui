import unittest
from pathlib import Path
from types import SimpleNamespace
from static_editor import package_args


class StaticEditors(unittest.TestCase):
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

"""Projection regressions using the generated AGE frontend and original files."""
import os
from pathlib import Path
from tempfile import TemporaryDirectory
import unittest
from unittest.mock import patch

from aace_app import analyze, resolve_app
from aace_app_view import emit
from aace_app_window import _desktop_code
from test_aace_demo_window import DEMOS


@unittest.skipUnless(os.environ.get("AACE_UI_FRONTEND") and os.environ.get("AUTO_PLAN_ARTIFACTS"),
                     "set AACE_UI_FRONTEND and AUTO_PLAN_ARTIFACTS")
class DemoFrontend(unittest.TestCase):
    def project(self, number):
        examples = Path(__file__).resolve().parents[1] / "examples/ui"
        directory, = examples.glob(number + "-*")
        package = resolve_app(directory)
        with TemporaryDirectory(dir=os.environ["AUTO_PLAN_ARTIFACTS"]) as temp:
            program = analyze(package, Path(os.environ["AACE_UI_FRONTEND"]), Path(temp) / "ast", 1)
        self.assertTrue(program.functions)
        self.assertNotIn(b"p64_eval_expr", _desktop_code(package))
        self.assertEqual(package, resolve_app(directory))

    def test_calculator(self):
        self.project("011")

    def test_clock(self):
        self.project("012")

    def test_mutable_records(self):
        self.project("014")

    def test_original_packages(self):
        for number in DEMOS:
            with self.subTest(number=number):
                self.project(number)

    def test_reject_wrong_input_or_record(self):
        def mismatch(*args):
            code, view = emit(*args)
            if view["records"]:
                view["records"]["faqs"].pop()
            else:
                view["inline_inputs"]["celsius"] = "__Input_fahrenheit"
            return code, view

        with patch("aace_app_view.emit", side_effect=mismatch):
            with self.assertRaisesRegex(ValueError, "projection mismatch: inline_inputs"):
                self.project("003")
            with self.assertRaisesRegex(ValueError, "projection mismatch: records"):
                self.project("010")

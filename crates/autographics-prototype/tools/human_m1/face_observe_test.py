"""Read-only numerical tests on the existing M1 revision 2 reference and AGE slots."""
from hashlib import sha256
import json
import unittest
from unittest.mock import patch

import numpy as np
from PIL import Image

from face_observe import DEPS, INDICES, MODEL, _measure, _model, observe

ROOT = DEPS.parent / "revision2"
VIEWS = ("face", "oblique", "profile")


def read(path):
    with Image.open(ROOT/path) as image:
        return np.asarray(image.convert("RGB"))


class ObserverContract(unittest.TestCase):
    def test_invalid_inputs(self):
        with self.assertRaisesRegex(ValueError, "uint8"):
            observe(np.empty(0), "face")
        with self.assertRaisesRegex(ValueError, "view"):
            observe(None, "side")

    def test_model_identity_before_loading(self):
        class WrongModel:
            def is_file(self):
                return True

            def read_bytes(self):
                return b"wrong model"

        with patch("face_observe.MODEL", WrongModel()):
            with self.assertRaisesRegex(ValueError, "bundle hash"):
                _model.__wrapped__()


@unittest.skipUnless(ROOT.is_dir() and MODEL.is_file(), "requires M1 revision 2 and vision-deps")
class ExistingSlotTests(unittest.TestCase):
    @classmethod
    def setUpClass(cls):
        cls.adults = read("refs/adult-face.png")
        cls.slot = np.array_split(np.array_split(cls.adults, 2)[0], 3, axis=1)[0]

    def check(self, rgb, view):
        before = sha256(rgb.tobytes()).digest()
        data = observe(rgb, view)
        self.assertEqual(sha256(rgb.tobytes()).digest(), before)
        json.dumps(data, allow_nan=False)
        if view == "profile":
            self.assertFalse(data["ok"])
            self.assertEqual(data["reason"], "profile_requires_contour")
            self.assertEqual(data["features"], {})
            self.assertEqual(data["points"], {})
            return
        self.assertTrue(data["ok"], data["reason"])
        self.assertTrue(0 < data["confidence"] <= 1.)
        self.assertTrue(2 <= data["samples"] <= 3)
        self.assertLessEqual(data["scatter"], .04)
        x = {name: np.asarray(point) for name, point in data["points"].items()}
        self.assertTrue(set(INDICES) <= x.keys())
        self.assertTrue(np.all((np.array(list(x.values())) >= 0)
                               & (np.array(list(x.values())) < rgb.shape[1::-1])))
        width = np.linalg.norm(x["cheek_r"] - x["cheek_l"])
        self.assertAlmostEqual(width, data["width_px"])
        f = data["features"]
        for name, point in (("ipd", "eye"), ("nose_width", "ala"),
                            ("jaw_width", "jaw"), ("mouth_width", "mouth")):
            span = np.linalg.norm(x[point+"_l"] - x[point+"_r"])
            self.assertAlmostEqual(f[name], span/width)
        self.assertAlmostEqual(f["eye_nose"] + f["nose_chin"], f["eye_chin"])
        self.assertLess(f["eye_nose"], f["eye_mouth"])
        self.assertLess(f["eye_mouth"], f["eye_chin"])

    def test_all_age_renders(self):
        for key in ("f1", "m1", "f2", "m2", "c1", "c2", "s1", "s2"):
            for view in VIEWS:
                with self.subTest(person=key, view=view):
                    self.check(read(f"{key}/{view}.png"), view)

    def test_reference_slots(self):
        for row in np.array_split(self.adults, 2):
            for view, slot in zip(VIEWS, np.array_split(row, 3, axis=1)):
                self.check(slot, view)
        for slot in np.array_split(np.array_split(read("refs/ages.png"), 2)[1], 4, axis=1):
            self.check(slot, "oblique")

    def test_fail_closed(self):
        for slot, view, reason in [(self.adults, "face", "multiple_faces"),
                                   (self.slot, "oblique", "view_mismatch"),
                                   (self.slot[:50], "face", "too_small")]:
            data = observe(slot, view)
            self.assertFalse(data["ok"])
            self.assertEqual(data["reason"], reason)
            self.assertEqual(data["confidence"], 0.)
            self.assertEqual(data["points"], {})
            self.assertEqual(data["features"], {})

    def test_repeatability_and_similarity_invariance(self):
        first = observe(self.slot, "face")
        self.assertTrue(first["ok"])
        self.assertEqual(first, observe(self.slot, "face"))
        # Change only coordinates in memory, never the original image.
        rot = np.array([[.8, .6], [-.6, .8]])
        q = {k: np.asarray(v) @ rot * .7 + (18, -6) for k, v in first["points"].items()}
        changed = _measure(q, first["width_px"] * .7)
        self.assertEqual(len(changed), 13)
        for name, value in first["features"].items():
            self.assertAlmostEqual(value, changed[name], places=12)


if __name__ == "__main__":
    unittest.main()

"""Read-only nose measurement checks. No image synthesis, editing or rendering."""
from hashlib import sha256
import json
from pathlib import Path
import unittest
from unittest.mock import patch

import numpy as np
from PIL import Image

import nose_measure as nm

ROOT = Path(__file__).resolve().parents[4] / "artifacts/age-human-m1/nose-v1"


def read(path):
    with Image.open(path) as image:
        return np.asarray(image.convert("RGB"))


class NumericChecks(unittest.TestCase):
    def test_input_contract(self):
        with self.assertRaises(ValueError):
            nm.measure(None, "unlisted")
        with self.assertRaises(ValueError):
            nm.measure(np.empty(0), "front")
        self.assertEqual(nm.measure(np.empty((0, 0, 3), np.uint8), "base")["reason"], "slot_too_small")

    def test_centres_units_and_outward_tilts(self):
        # Supply point clouds directly. Principal axes slope down towards
        # the outer edges, after accounting for the common roll angle.
        centers = np.array([[10., 50.], [110., 50.]])
        rectangle = np.array([(x, y) for x in range(-15, 16) for y in range(-5, 6)])

        def rotate(deg):
            a = np.deg2rad(deg)
            return np.array([[np.cos(a), np.sin(a)], [-np.sin(a), np.cos(a)]])

        features = []
        for roll in (0., 8.):
            samples = [((rectangle @ rotate(tilt)+p) @ rotate(roll), p @ rotate(roll))
                       for p, tilt in zip(centers, (-30., 30.))]
            with patch.object(nm, "_component", side_effect=samples):
                f, points, d = nm._pair(None, centers, .28)
            np.testing.assert_allclose(points, centers @ rotate(roll))
            self.assertAlmostEqual(d, 100.)
            self.assertAlmostEqual(f["tilt_l"], 30.)
            self.assertAlmostEqual(f["tilt_r"], 30.)
            self.assertGreater(f["width"], f["height"])
            self.assertTrue(0 < f["gap"] < 1)
            features.append(f)
        for key in features[0]:
            self.assertAlmostEqual(features[0][key], features[1][key])

    def test_round_component_has_no_orientation(self):
        centers = np.array([[0., 0.], [100., 0.]])
        round_cloud = np.array([(x, y) for x in range(-10, 11) for y in range(-10, 11)
                                if x*x+y*y <= 100])
        with patch.object(nm, "_component", side_effect=[(round_cloud+p, p) for p in centers]):
            f, _, _ = nm._pair(None, centers, .28)
        self.assertNotIn("tilt_l", f)
        self.assertNotIn("tilt_r", f)
        self.assertAlmostEqual(f["width"], .2, delta=.005)
        self.assertAlmostEqual(f["width"], f["height"])


@unittest.skipUnless((ROOT/"refs/f1.png").exists() and (ROOT/"before/m1/base.png").exists(),
                     "requires the original nose-v1 slots and AGE baseline")
class ExistingSlots(unittest.TestCase):
    def check(self, pixels, view):
        digest = sha256(pixels.tobytes()).digest()
        result = nm.measure(pixels, view)
        self.assertEqual(digest, sha256(pixels.tobytes()).digest())
        json.dumps(result, allow_nan=False)
        if view in ("left", "right"):
            self.assertEqual(result["reason"], "oblique_qualitative_only")
            self.assertFalse(result["ok"])
            self.assertEqual(result["features"], {})
            return
        self.assertTrue(result["ok"], result["reason"])
        self.assertTrue(0. < result["confidence"] <= 1.)
        self.assertEqual(result["features"].keys(), result["units"].keys())
        features, points, d = result["features"], result["points"], result["ruler_px"]
        for x, y in points.values():
            self.assertTrue(0 <= x < pixels.shape[1] and 0 <= y < pixels.shape[0])
        if view == "profile":
            self.assertAlmostEqual(d, points["base"][1]-points["tip"][1])
            self.assertAlmostEqual(features["projection"], (points["base"][0]-points["tip"][0])/d)
        else:
            self.assertLess(points["center_l"][0], pixels.shape[1]/2)
            self.assertGreater(points["center_r"][0], pixels.shape[1]/2)
            self.assertAlmostEqual(d, np.linalg.norm(np.subtract(points["center_l"], points["center_r"])))
            for name in ("width", "height"):
                self.assertAlmostEqual(features[name], .5*(features[name+"_l"]+features[name+"_r"]))
            self.assertTrue(0. < features["gap"] < 1.)
            self.assertLessEqual(result["center_drift"], .06)

    def test_fixed_reference_layout_and_age_baseline(self):
        for key in ("f1", "m1"):
            sheet = read(ROOT/"refs"/(key+".png"))
            self.assertEqual(sheet.shape, (1024, 1536, 3))
            for i, view in enumerate(nm.VIEWS):
                with self.subTest(actor=key, view=view):
                    x, y = 512*(i % 3), 512*(i // 3)
                    self.check(sheet[y:y+512, x:x+512], view)
                    self.check(read(ROOT/"before"/key/(view+".png")), view)

    def test_repeated_and_rejected_observations(self):
        front = read(ROOT/"before/f1/front.png")
        self.assertEqual(nm.measure(front, "front"), nm.measure(front, "front"))
        self.assertFalse(nm.measure(front, "profile")["ok"])
        backdrop = read(ROOT/"before/f1/profile.png")[:110, :110]
        for view in ("front", "profile", "base"):
            missing = nm.measure(backdrop, view)
            self.assertFalse(missing["ok"])
            self.assertEqual(missing["features"], {})
            self.assertEqual(missing["confidence"], 0.)


if __name__ == "__main__":
    unittest.main()

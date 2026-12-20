"""Numerical regressions and read-only checks on the frozen nose-v1 slots."""
from copy import deepcopy
from hashlib import sha256
import json
from pathlib import Path
import unittest

import numpy as np
from PIL import Image

import nose_contours as contours
import nose_measure as original


ROOT = Path(__file__).resolve().parents[4] / "artifacts/age-human-m1/nose-v1"


def pixels(path):
    with Image.open(path) as image:
        return np.asarray(image.convert("RGB"))


class NumericTests(unittest.TestCase):
    def test_area_conservation_and_direction(self):
        # Local point clouds, in ruler coordinates. No image data involved.
        points = np.array([(x, y) for x in range(-36, 37) for y in range(-14, 15)])
        r = contours._radius(points, 100.)
        self.assertAlmostEqual(np.mean(r**2)*np.pi, len(points)/100.**2, places=12)
        self.assertGreater(r[0], r[contours.RAYS//4])
        np.testing.assert_allclose(r, np.roll(r, contours.RAYS//2), atol=1e-12)
        dented = points[(points[:, 0] < 22) | (abs(points[:, 1]) > 7)]
        dent = contours._radius(dented, 100.)
        self.assertLess(dent[0], r[0])
        self.assertAlmostEqual(dent[contours.RAYS//2], r[contours.RAYS//2])

    def test_signed_turns_and_units(self):
        t = np.linspace(-1., 1., contours.PROFILE_STEPS+1)
        np.testing.assert_allclose(contours._turns(2.*t), 0.)
        np.testing.assert_allclose(contours._turns(abs(t)), [0., 0., 0., 90., 0., 0., 0.])
        np.testing.assert_allclose(contours._turns(-abs(t)), [0., 0., 0., -90., 0., 0., 0.])

    def test_invalid_and_mismatched_views(self):
        a = dict(view="base", ok=True, ruler="opening_center_distance", stability=1.,
                 threshold_mae=0., curve=[[.2]*contours.RAYS]*2)
        b = deepcopy(a)
        b["curve"] = [[.18]*contours.RAYS, [.22]*contours.RAYS]
        err = contours.compare(a, b)
        self.assertAlmostEqual(err["error"], .02)
        self.assertAlmostEqual(err["asymmetry"], .04)
        for bad in (dict(b, view="low"), dict(b, ok=False, reason="rejected"),
                    dict(b, ruler="incompatible"), dict(b, curve=[]),
                    dict(b, curve=[[float("nan")]*contours.RAYS]*2)):
            result = contours.compare(a, bad)
            self.assertFalse(result["ok"])
            self.assertIsNone(result["error"])


@unittest.skipUnless((ROOT/"refs/f1.png").is_file() and (ROOT/"after/m1/base.png").is_file(),
                     "requires original nose-v1 slot references and paired AGE screenshots")
class FrozenSlots(unittest.TestCase):
    def test_anchors_stability_and_statistics(self):
        for key in ("f1", "m1"):
            sheet = pixels(ROOT/"refs"/(key+".png"))
            self.assertEqual(sheet.shape, (1024, 1536, 3))
            for i, view in enumerate(original.VIEWS):
                x, y = (i % 3)*512, (i // 3)*512
                ref = sheet[y:y+512, x:x+512]
                observed = []
                for phase in ("refs", "before", "after"):
                    with self.subTest(key=key, view=view, phase=phase):
                        a = ref if phase == "refs" else pixels(ROOT/phase/key/(view+".png"))
                        digest = sha256(a.tobytes()).digest()
                        data = contours.describe(a, view)
                        self.assertEqual(sha256(a.tobytes()).digest(), digest)
                        json.dumps(data, allow_nan=False)
                        observed.append(data)
                        if view in ("left", "right"):
                            self.assertFalse(data["ok"])
                            self.assertEqual(data["reason"], "oblique_qualitative_only")
                            continue
                        v1 = original.measure(a, view)
                        self.assertTrue(data["ok"], data["reason"])
                        self.assertEqual(data["points"], v1["points"])
                        self.assertEqual(data["ruler_px"], v1["ruler_px"])
                        self.assertTrue(0. < data["stability"] <= v1["confidence"])
                        self.assertAlmostEqual(data["stability"],
                                               v1["confidence"]*np.exp(-data["threshold_mae"]/.04))
                        self.assertEqual(contours.compare(data, data)["error"], 0.)
                for test in observed[1:]:
                    result = contours.compare(observed[0], test)
                    json.dumps(result, allow_nan=False)
                    if view in ("left", "right"):
                        self.assertIsNone(result["error"])
                        continue
                    self.assertTrue(result["ok"])
                    self.assertEqual(result, contours.compare(test, observed[0]))
                    diff = np.subtract(test["curve"], observed[0]["curve"])
                    self.assertAlmostEqual(result["error"], abs(diff).mean())
                    if view == "profile":
                        self.assertEqual(len(test["turns_deg"]), 7)
                        self.assertGreaterEqual(result["curvature_deg"], 0.)
                    else:
                        self.assertAlmostEqual(result["asymmetry"], abs(diff[0]-diff[1]).mean())

    def test_repeatability_and_missing_contour(self):
        for view in ("profile", "low"):
            im = pixels(ROOT/"after/f1"/(view+".png"))
            self.assertEqual(contours.describe(im, view), contours.describe(im, view))
        background = pixels(ROOT/"before/f1/profile.png")[:110, :110]
        for view in ("front", "profile"):
            self.assertFalse(contours.describe(background, view)["ok"])


if __name__ == "__main__":
    unittest.main()

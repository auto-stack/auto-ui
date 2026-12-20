"""Numeric tests and read-only regression checks on AI plates and V5 outputs only."""
import json
from pathlib import Path
import unittest

import numpy as np

import face_v6_image as image
import nose_contours

ROOT = Path(__file__).resolve().parents[4]/"artifacts/age-human-m1/nose-v5-final"


def record(curve, view="profile"):
    return dict(ok=True, reason="", ruler=image.RULER[view], curve=curve.tolist(),
                variants=[curve.tolist(),curve.tolist()])


class NumericChecks(unittest.TestCase):
    def test_profile_scale_translation_and_crop(self):
        def measure(span, origin, h):
            y,x = np.ogrid[:h,:150]
            field = x-(origin+.25*(y-42))
            anchors = dict(ok=True,points=dict(tip=[origin,42]),ruler_px=span)
            return image._profile(field,0.,anchors)
        for span,origin in ((32,23.),(56,40.)):
            np.testing.assert_allclose(measure(span,origin,170),image.HEIGHTS*.25,atol=1e-12)
        self.assertIsNone(measure(56,40.,147))  # Last point visible, filter support cropped.
        self.assertIsNone(measure(32,1.,170))    # Background margin fails.

    def test_seam_needs_both_flanks_and_no_second_candidate(self):
        y = np.arange(151)
        line = 145.-80.*np.exp(-((y-70.)/4)**2)
        self.assertAlmostEqual(image._seam(line),1.1)
        self.assertIsNone(image._seam(line[:78]))
        self.assertIsNone(image._seam(line-70.*np.exp(-((y-109.)/4)**2)))
        self.assertIsNone(image._seam(line*0.+10.))
        line[62:64] = np.nan
        self.assertIsNone(image._seam(line))

    def test_fixed_bands_and_paired_perturbations(self):
        r = np.zeros(61)
        old = record(np.where(image.HEIGHTS>1.5,.10,0.))
        new = record(np.where(image.HEIGHTS>1.5,.05,0.))
        scores = image.compare("profile",dict(reference=record(r),before=old,after=new))["errors"]
        self.assertEqual(scores["nose"]["before"],0.)
        self.assertEqual(scores["philtrum"]["before"],0.)
        self.assertAlmostEqual(scores["upper_lip"]["delta"],-5.*12/13)
        self.assertAlmostEqual(scores["midface"]["before"],10.*12/29)
        self.assertLess(scores["midface"]["delta_range_pp"][1],0.)
        new["variants"][0] = np.full(61,.2).tolist()
        mixed = image.compare("profile",dict(reference=record(r),before=old,after=new))
        self.assertGreater(mixed["errors"]["midface"]["delta_range_pp"][1],0.)

    def test_missing_never_scores_zero(self):
        bad = dict(ok=False,reason="unseen")
        profile = record(np.zeros(61))
        front = record(np.ones(9),"front")
        missing = image.compare("front",dict(reference=bad,before=front,after=front))
        self.assertFalse(missing["ok"])
        self.assertEqual(missing["errors"],{})
        yes = image.compare("profile",dict(reference=profile,before=profile,after=profile))
        totals = image.summary(dict(a=dict(front=missing,profile=yes)))
        self.assertEqual(totals["front"]["count"],0)
        self.assertIsNone(totals["front"]["errors"]["lip_line"]["after"])
        self.assertEqual(totals["profile"]["errors"]["total"]["after"],0.)
        self.assertEqual(totals["profile"]["used"],["a"])

    def test_reject_different_scale_or_nonfinite(self):
        d = record(np.ones(9),"front")
        for wrong in (dict(ruler="other"),dict(curve=[np.nan]*9)):
            with self.assertRaises(ValueError):
                image.compare("front",dict(reference=d,before=d,after=d|wrong))


@unittest.skipUnless((ROOT/"refs/f1.png").is_file() and (ROOT/"studies/param/c/front.png").is_file(),
                     "requires original AI plates and V5 AGE captures")
class FrozenV5(unittest.TestCase):
    def test_five_pairs_and_legacy_profile_ruler(self):
        usable = []
        for key,_,plate,folders in image.cases():
            sheet = image.rgb(ROOT/plate)
            for view in ("profile","front"):
                with self.subTest(key=key,view=view):
                    x,y,r,b = image.box(view)
                    reference = sheet[y:b,x:r]
                    v5 = image.rgb(ROOT/folders[1]/key/(view+".png"))
                    obs = [image.observe(picture,view) for picture in (reference,v5)]
                    if view=="profile":
                        for measured,picture in zip(obs,(reference,v5)):
                            original = nose_contours.describe(picture,view)
                            self.assertTrue(measured["ok"],measured["reason"])
                            self.assertEqual(len(measured["curve"]),61)
                            self.assertEqual(measured["ruler_px"],original["ruler_px"])
                            np.testing.assert_allclose(measured["curve"][:33],original["curve"][32:],
                                                       atol=1e-10,rtol=0)
                    elif all(o["ok"] for o in obs):
                        usable.append(key)
                        self.assertEqual([len(o["curve"]) for o in obs],[9,9])
                    json.dumps(obs,allow_nan=False)
        self.assertEqual(usable,["f1","m1","a"])


if __name__=="__main__":
    unittest.main()

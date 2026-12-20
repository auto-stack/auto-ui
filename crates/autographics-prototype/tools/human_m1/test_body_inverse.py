"""Run offline with python -B -m unittest test_body_inverse in this directory."""
from functools import partial
import json
import unittest

import numpy as np

import body_inverse as inv
from revision import ALL, WORK, build, paths, sculpt, transfer
from surface import hm08


def samples():
    # Synthetic observations test the inverse problem independently of the
    # image extraction step. They do not represent the final reference plates.
    before = dict(front=dict(shoulder=.255, chest=.19, waist=.17, hip=.196, knee=.069, calf=.067,
                             crotch_y=.53, wrist_y=.45, elbow_y=.33),
                  side=dict(chest=.132, waist=.109, hip=.126, knee=.072, calf=.075))
    target = {view: {name: v*1.09 for name, v in row.items()} for view, row in before.items()}
    target["front"].update(crotch_y=.515, wrist_y=.454, elbow_y=.334)
    return before, target


class Inverse(unittest.TestCase):
    def test_pose_anchors(self):
        a = {"front": {"shoulder": .24, "arm_span": .48, "stance": .16}}
        b = {"front": {"shoulder": .25, "arm_span": .37, "stance": .24}}
        for key in ("c1", "s2", "f2"):
            fit = inv.fit(key, a, b)
            self.assertGreater(fit["coefficients"]["shoulder"], 0.)
            self.assertEqual(fit["coefficients"]["arm_length"], 0.)
            self.assertEqual(fit["pose"]["arm_span"], -inv.pose_limits(key)["arm_span"])
            self.assertEqual(fit["pose"]["stance"], inv.pose_limits(key)["stance"])
            bad = dict(fit, pose=dict(fit["pose"], stance=.3))
            with self.assertRaises(ValueError):
                inv.apply({}, {}, bad)
        self.assertFalse(any(inv.fit("c1", a, {})["pose"].values()))

    def test_robust_and_sparse(self):
        before, target = samples()
        self.assertFalse(any(inv.fit("m1", before, before)["coefficients"].values()))
        one = {"front": {"knee": .08}, "side": {"knee": .09}}
        self.assertFalse(any(inv.fit("f1", before, one)["coefficients"].values()))
        target["side"] = {"calf": float("nan"), "chest": .27}
        target["front"].update(waist=.34, wrist_y=None, crotch_y=.8)
        fit = inv.fit("f1", before, target)
        json.dumps(fit, allow_nan=False)
        for key in ("arm_length", "leg_length", "waist_x", "knee_z", "chest_z", "calf_z"):
            self.assertEqual(fit["coefficients"][key], 0.)
        self.assertGreater(fit["coefficients"]["calf_x"], 0.)
        target.update(back={"hip": .07}, face={"lip": .11})
        target["front"]["head_w"] = .42
        self.assertEqual(inv.fit("f1", before, target), fit)

    def test_age_policy_and_replay(self):
        before, target = samples()
        for key in ALL:
            fit = inv.fit(key, before, target)
            half = inv.fit(key, before, target, damping=.5)
            for name, k in fit["coefficients"].items():
                self.assertLessEqual(abs(k), inv.limits(key)[name])
                self.assertAlmostEqual(.5*k, half["coefficients"][name])
                if key in inv.TRACKSUITS and name.split("_")[0] in inv.TORSO:
                    self.assertEqual(k, 0.)
                else:
                    self.assertGreater(k, 0.)
            for name, value in (("waist_x", .09), ("shoulder", float("nan")), ("calf_z", True)):
                broken = json.loads(json.dumps(fit))
                broken["coefficients"][name] = value
                with self.assertRaises(ValueError):
                    inv.apply({}, {}, broken)
        target["side"]["knee"] = .059
        self.assertEqual(inv.fit("c1", before, target)["coefficients"]["knee_x"], 0.)
        for bad in (-.4, 1.3, True, float("inf")):
            with self.assertRaises(ValueError):
                inv.fit("m1", before, target, damping=bad)

    def test_registered_templates_and_dressed_transfer(self):
        cage = hm08()[0]
        before, target = samples()
        for key in ALL:
            root, ref = paths(key, WORK/"ages-v1")
            source = json.loads(ref.read_text(encoding="utf8"))["cases"][key]
            with (self.subTest(key=key),
                  np.load(root/"body"/(key+".npz"), allow_pickle=False) as original,
                  np.load(root/"head"/(key+".npz"), allow_pickle=False) as head,
                  np.load(root/"head/open-probes.npz", allow_pickle=False) as probes):
                b, h, case, stats = sculpt(key, original, head, source)
                h["surface_builder"] = partial(build, case)
                for mesh in (b, h):
                    for v in mesh.values():
                        if isinstance(v, np.ndarray):
                            v.flags.writeable = False
                p = inv.fit(key, before, target)
                # A pose change cannot acquire credit for lengthening a limb.
                for sign in (-1., 1.):
                    pose = {n: sign*k for n, k in inv.pose_limits(key).items()}
                    only = dict(p, coefficients=dict.fromkeys(p["coefficients"], 0.), pose=pose)
                    bp, hp = inv.apply(b, h, only)
                    v, u = h["v"], hp["v"]
                    foot = cage[:, 1]<.145
                    np.testing.assert_array_equal(v[foot, 1:], u[foot, 1:])
                    delta = .5*pose["stance"]*np.ptp(v[:, 1])
                    np.testing.assert_allclose(u[foot, 0]-v[foot, 0],
                                               delta*np.sign(cage[foot, 0]), atol=1.e-9)
                    forearm = (cage[:, 0]>.38) & (cage[:, 1]>1.3)
                    def radial(a):
                        return np.linalg.norm(a[forearm]-a[forearm].mean(axis=0), axis=1)
                    np.testing.assert_allclose(radial(v), radial(u), atol=1.e-12)
                    self.assertGreater(sign*(np.ptp(u[:, 0])-np.ptp(v[:, 0])), 0.)
                    self.assertGreater(sign*(bp["left_ankle"][0]-b["left_ankle"][0]), 0.)
                    self.assertGreater(sign*(bp["left_wrist"][0]-b["left_wrist"][0]), 0.)
                    np.testing.assert_array_equal(u[h["neck_blend"]>0], v[h["neck_blend"]>0])
                b1, h1 = inv.apply(b, h, p)
                b2, h2 = inv.apply(b, h, json.loads(json.dumps(p, allow_nan=False)))
                for a, m, replay in ((b, b1, b2), (h, h1, h2)):
                    for name, v in a.items():
                        if isinstance(v, np.ndarray):
                            self.assertFalse(np.shares_memory(v, m[name]))
                            np.testing.assert_array_equal(replay[name], m[name])
                fixed = (h["neck_blend"]>0) | (cage[:, 1]<.09)
                np.testing.assert_array_equal(h["v"][fixed], h1["v"][fixed])
                for pose in ("mouth", "smile"):
                    if pose in h:
                        np.testing.assert_allclose(h1[pose]-h1["v"], h[pose]-h["v"], atol=1.e-12)
                np.testing.assert_array_equal(h["eyes"], h1["eyes"])
                for part in ("head", "neck", "jaw", "left_eye", "right_eye"):
                    np.testing.assert_array_equal(b[part], b1[part])
                self.assertGreater(b1["left_wrist"][0], b["left_wrist"][0])
                self.assertGreater(b1["pelvis"][1], b["pelvis"][1])
                self.assertGreater(b1["right_knee"][1], b["right_knee"][1])
                report = inv.metrics(b, b1, key, h, h1)
                self.assertEqual(report["height_before_mm"], report["height_after_mm"])
                if key in inv.TRACKSUITS:
                    self.assertIsNone(report["waist_hip_after_mm"])
                    self.assertEqual(case["wardrobe"], "tracksuit")
                else:
                    baseline = stats["section_check"]
                    for metric in ("waist_hip", "volume_proxy"):
                        unit = "_kg" if metric=="volume_proxy" else "_mm"
                        np.testing.assert_allclose(report[metric+"_before"+unit],
                                                   baseline[metric+"_after"+unit], atol=.001)
                    self.assertGreater(report["waist_hip_after_mm"][0], report["waist_hip_before_mm"][0])
                    # Wrists entering the measurement window must not affect the torso hull.
                    intrusion = dict(b, v=b["v"].copy())
                    intrusion["v"][np.abs(cage[:, 0])>.67, 0] *= .45
                    arm = inv.metrics(b, intrusion, key)
                    np.testing.assert_allclose(arm["waist_hip_before_mm"], arm["waist_hip_after_mm"])
                # Verify the worst supported compound excursions in both directions.
                for sign in (-1., 1.):
                    extremes = dict(p, coefficients={n: sign*k for n, k in inv.limits(key).items()})
                    _, full = inv.apply(b, h, extremes)
                    _, half = inv.apply(b, h, extremes, damping=.5)
                    np.testing.assert_allclose(half["v"], .5*(h["v"]+full["v"]), atol=1.e-12)
                combined = dict(p, pose={name: -cap for name, cap in inv.pose_limits(key).items()})
                posed_body, posed_head = inv.apply(b, h, combined)
                surf, pivot, info, extras = transfer(posed_body, posed_head, probes)
                self.assertEqual(info["coincident_max_delta"], 0.)
                self.assertTrue(all(q>0 for q in info["morph_delta_max_mm"].values()))
                self.assertTrue(np.isfinite(pivot).all() and np.isfinite(surf[0]).all())
                self.assertEqual(len(extras), 2)


if __name__ == "__main__":
    unittest.main()

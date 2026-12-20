"""Offline multiview regressions. No renderer, image synthesis or model cache."""
from copy import deepcopy
import json
from pathlib import Path
import unittest
from unittest.mock import patch

import numpy as np

import face_inverse as face
import multiview as mv
import mv_measure as measure
from surface import hm08


class LayoutAndContours(unittest.TestCase):
    def test_plate_integrity_and_partition(self):
        # Only the plate metadata is needed. No image pixels are opened.
        plate = dict(file="plate.png", sha256="a"*64, rows=["f1"], y=[0, 240],
                     views=list(measure.FIT + measure.HOLDOUT), x=list(range(0, 601, 100)))

        def layout(**changes):
            manifest = dict(version=1, plates=[dict(plate, **changes)])
            with (patch.object(measure, "read_json", return_value=manifest),
                  patch.object(measure, "digest", return_value=plate["sha256"]),
                  patch.object(measure.Image, "open") as opened):
                opened.return_value.__enter__.return_value.size = (600, 240)
                return measure.slots(Path("."), "layout.at")

        self.assertEqual(layout()["people"]["f1"]["face"]["box"], [0, 0, 100, 240])
        for bad in [dict(file="../other.png"), dict(sha256="b"*64), dict(y=[0, 241]),
                    dict(x=[0, 100, 120, 300, 400, 500, 600]), dict(y=[False, 240]),
                    dict(views=["face"]*6), dict(views=[*measure.FIT, None, "back"])]:
            with self.subTest(bad=bad), self.assertRaises(ValueError):
                layout(**bad)

    def test_bad_bounds_and_subject_source(self):
        a = np.arange(20).reshape(4, 5)
        with self.assertRaisesRegex(ValueError, "slot too small"):
            measure.reference_mask(a, True)
        np.testing.assert_array_equal(measure.region(a, [1, 1, 4, 3]), a[1:3, 1:4])
        for box in ([-1, 0, 3, 2], [1, 1, 1, 2], [0., 0, 3, 2], [0, 1, 3, 5]):
            with self.assertRaises(ValueError):
                measure.region(a, box)
        report = dict(shots=[dict(name="front", subject_masks={"f1": "masks/../front.png"})])
        with self.assertRaisesRegex(ValueError, "mask source"):
            measure.silhouette(Path("."), report, "front", "f1")

    def test_numeric_section_guards(self):
        self.assertEqual(measure.runs([1, 1, 0, 1, 0, 1, 1], 2), [(0, 2), (5, 7)])
        # Constant-width section samples isolate normalization and rejection
        # of merged legs. A doubled sampling grid must give identical ratios.
        row = (np.arange(140) >= 55) & (np.arange(140) < 85)
        sections = np.broadcast_to(row, (200, len(row)))
        f = measure.body_shape(sections, "front")["features"]
        self.assertAlmostEqual(f["chest"], 30 / 200)
        self.assertNotIn("knee", f)
        self.assertNotIn("stance", f)
        doubled = np.broadcast_to(np.repeat(row, 2), (400, 280))
        self.assertEqual(measure.body_shape(doubled, "front")["features"], f)
        with self.assertRaises(ValueError):
            measure.component(sections[:, :10])
        with self.assertRaises(ValueError):
            measure.body_shape(sections[:110], "front")
        with self.assertRaises(ValueError):
            measure.side_shape(sections)


class HeadControls(unittest.TestCase):
    def test_projected_displacements_and_near_plane(self):
        camera = dict(eye=[0., 0., 1.], target=[0., 0., 0.], fov=90.)
        v = np.array([[x, y, 0.] for y in (0., .1) for x in (-.1, 0., .1)])
        np.testing.assert_allclose(face.project(v[[1, 5]], camera), [[440., 540.], [494., 486.]])
        with self.assertRaises(ValueError):
            face.project(np.array([[0., 0., .95]]), camera)
        field = np.zeros((6, 3, 1))
        field[:, 0, 0] = .001
        xy = np.array([[435., 537.]])
        track = face.correspond(v, field, camera, xy, np.ones(6, dtype=bool))
        np.testing.assert_allclose(track(np.array([0.])), xy)
        np.testing.assert_allclose(track(np.array([2.])), xy + (1.08, 0.))

    def test_limits_and_invalid_replay(self):
        np.testing.assert_allclose(face.limits("c1"), .6 * face.limits("f1"))
        for damping in (-.1, 1.1, float("nan"), True, "0.5"):
            with self.assertRaises(ValueError):
                face.fit("c1", {}, {}, {}, {}, damping=damping)
        params = dict.fromkeys(face.AXES, 0.)
        for bad in (dict(key="f1"), dict(version=2), dict(coefficients_mm={}),
                    dict(coefficients_mm=dict(params, nose_tip=True)),
                    dict(coefficients_mm=dict(params, nose_tip="0.2")),
                    dict(coefficients_mm=dict(params, nose_tip=float("nan"))),
                    dict(coefficients_mm=dict(params, nose_tip=face.LIMITS["nose_tip"]))):
            controls = dict(version=1, key="c1", coefficients_mm=params)
            controls.update(bad)
            with self.assertRaises(ValueError):
                face.apply("c1", {}, {}, controls)

    def test_frozen_controls_preserve_pose_deltas(self):
        v, quads = hm08()[:2]  # Checked-in neutral cage, independent of fitted assets.
        v = v.astype(float)
        h = dict(v=v, faces=quads, neck_blend=(v[:, 1] > 1.51).astype(float),
                 eyes=face.landmarks.eyes(v)[0], mouth=v.copy(), smile=v.copy())
        h["mouth"][523, 1] -= .008
        h["smile"][520, 1] += .001
        for a in h.values():
            a.flags.writeable = False
        coeff = dict.fromkeys(face.AXES, 0.)
        coeff.update(brow=.32, nose_tip=.76)
        controls = dict(version=1, key="c1", coefficients_mm=coeff)
        changed, style = face.apply("c1", h, {}, controls)
        replay, _ = face.apply("c1", h, {}, json.loads(json.dumps(controls, sort_keys=True)))
        np.testing.assert_array_equal(replay["v"], changed["v"])
        np.testing.assert_array_equal(changed["v"][h["neck_blend"] == 0], v[h["neck_blend"] == 0])
        self.assertGreater(changed["v"][297, 2], v[297, 2])
        self.assertAlmostEqual(style["brow_offset_mm"], .32)
        for pose in ("mouth", "smile"):
            np.testing.assert_allclose(changed[pose]-changed["v"], h[pose]-v, atol=1e-12)


class FitIsolation(unittest.TestCase):
    def test_same_intersection_and_missing_score(self):
        ref = dict(features=dict(ipd=.41, eye_open=.07, eye_width=.2))
        old = dict(features=dict(ipd=.46, eye_open=.09, eye_width=.01))
        new = dict(features=dict(ipd=.42, eye_open=.05))
        score = mv.compare_features("face", ref, old, new)
        self.assertEqual(set(score["values"]), {"ipd", "eye_open"})
        self.assertAlmostEqual(score["before"], 3.5)
        self.assertAlmostEqual(score["after"], 1.5)
        missing = mv.compare_features("face", ref, old, {})
        self.assertEqual((missing["n"], missing["before"], missing["after"]), (0, None, None))
        rows = {v: dict(features=dict.fromkeys(mv.FORMATS[v], .1)) for v in measure.FIT}
        after = deepcopy(rows)
        del after["profile"]["features"]["chin"]  # Dropping a difficult point must not win.
        self.assertIsNone(mv.objective(rows, rows, after, "head"))

    def test_bad_values_excluded_in_all_phases(self):
        for value in (None, True, "0.2", float("nan"), float("inf")):
            for phase in range(3):
                with self.subTest(invalid=value, phase=phase):
                    rows = [dict(features=dict(ipd=x, eye_width=.2)) for x in (.4, .41, .42)]
                    rows[phase]["features"]["eye_width"] = value
                    row = mv.compare_features("face", *rows)
                    self.assertEqual(set(row["values"]), {"ipd"})
                    self.assertAlmostEqual(row["before"], 1.)
                    self.assertAlmostEqual(row["after"], 2.)

    def test_fit_never_requests_held_out_views(self):
        self.assertEqual(set(measure.FIT), {"face", "profile", "front", "side"})
        self.assertEqual(set(measure.HOLDOUT), {"oblique", "back"})

        def rows(head, body):
            return {v: dict(features=dict.fromkeys(mv.FORMATS[v], head if v in measure.HEAD else body))
                    for v in measure.FIT}

        src = (None, None, None, None, {"shots": [{"name": v} for v in measure.FIT+measure.HOLDOUT]})
        with (patch.object(mv, "neutral", return_value=src),
              patch.object(mv, "references", return_value=rows(.2, .2)) as refs,
              patch.object(mv, "renders", side_effect=[rows(.3, .3), rows(.2, .22), rows(.22, .2)]) as shots,
              patch.object(mv, "fit_face", return_value={"coefficients_mm": {"brow": 1.}}) as fit,
              patch.object(mv, "fit_body", return_value={"coefficients": {"calf_x": .02}}),
              patch.object(mv, "stage"), patch.object(mv, "deformed"), patch.object(mv, "render"),
              patch.object(mv, "digest", return_value="a"*64)):
            recipe, _ = mv.fit_one(Path("."), "f1", {}, None, Path("trials"))
        self.assertEqual(refs.call_args.args[-1], measure.FIT)
        self.assertTrue(all(call.args[-1] == measure.FIT for call in shots.call_args_list))
        self.assertEqual(set(fit.call_args.args[4]), set(measure.FIT))
        self.assertEqual(recipe["head"]["damping"], 1.)
        self.assertEqual(recipe["body"]["damping"], .5)


if __name__ == "__main__":
    unittest.main()

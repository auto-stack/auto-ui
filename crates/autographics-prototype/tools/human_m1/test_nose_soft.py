"""Small synthetic scan, deformation and in-memory mesh tests. No external assets."""
from hashlib import sha256
import struct
import unittest
from unittest.mock import patch

import numpy as np

import nose_scan as scan
import nose_soft as soft
import nose_soft_fit as fit
from nose_soft_report import winner


class StudySelection(unittest.TestCase):
    def test_all_prior_probes_are_in_range(self):
        prior = fit.read_json(fit.PRIOR)
        self.assertEqual(prior["version"], 2)
        for offset in [{}, *prior["offsets"]]:
            self.assertTrue(set(offset) <= soft.BOUNDS.keys())
            soft.limits({k: round(v+offset.get(k, 0.), 7) for k,v in prior["centre"].items()})

    def test_rank_penalizes_regression_and_rejects_invalid_geometry(self):
        old = dict(ratio=1., curve=1., turn=1.)
        # A view that worsens by one point is penalized more strongly
        # than the same absolute improvement in another camera.
        mid = fit.view_loss(old, old)
        self.assertGreater(fit.view_loss(dict(old, curve=2.), old)-mid,
                           mid-fit.view_loss(dict(old, curve=0.), old))
        accepted = dict(trial="01", score=1., parameters={"x":1}, glb_sha256="a")
        alternate = dict(accepted, trial="02", score=1.5)
        search = dict(attempts=[dict(trial="00", rejected="collision"), accepted, alternate])
        self.assertEqual(winner(search, accepted), accepted)
        with self.assertRaises(ValueError):
            winner(search, alternate)
        with self.assertRaises(ValueError):
            winner(search, dict(accepted, glb_sha256="b"))

    def test_damped_step_keeps_physical_bounds(self):
        centre = fit.read_json(fit.PRIOR)["centre"]
        a, b = dict(centre, roll=.79), dict(centre, roll=-.55)
        result = fit.proposal([(dict(parameters=a, score=1.), np.array([2., 1.])),
                               (dict(parameters=b, score=2.), np.array([4., 1.]))], 1.)
        soft.limits(result)
        self.assertEqual(result["roll"], soft.BOUNDS["roll"][1])
        self.assertEqual(a["roll"], .79)


class ScanGeometry(unittest.TestCase):
    def test_reject_unknown_archive_before_parsing(self):
        archive = b"wrong input"
        with (patch.object(scan.Path, "read_bytes", return_value=archive),
              patch.object(scan, "ZipFile") as opener):
            with self.assertRaisesRegex(ValueError, "pinned"):
                scan.read_scan("unused.zip")
            opener.assert_not_called()

    def test_reject_bad_ply_or_terms(self):
        # Exercise both inner checks independently, without reading a real archive.
        archive, trusted = b"unit fixture", b"synthetic payload"
        with (patch.object(scan.Path, "read_bytes", return_value=archive),
              patch.object(scan, "ZIP_SHA", sha256(archive).hexdigest()),
              patch.object(scan, "PLY_SHA", sha256(trusted).hexdigest()),
              patch.object(scan, "ZipFile") as opener):
            for payload, terms in [(b"changed", b"Attribution 3.0 Unported"), (trusted, b"")]:
                opener.return_value.__enter__.return_value.read.side_effect = [payload, terms]
                with self.assertRaisesRegex(ValueError, "source or attribution"):
                    scan.read_scan("unused.zip")

    def test_clamped_projection_and_winding(self):
        p = np.array([[0., 0., 0.], [2., 0., 0.], [0., 2., 0.]])
        f = np.array([[0, 1, 2]])
        x = np.array([[.4, .2, -1.], [2., 2., 3.], [-1., -2., 2.], [.5, -.6, 0.]])
        expected = np.array([[.4, .2, 0.], [1., 1., 0.], [0., 0., 0.], [.5, 0., 0.]])
        for sign in (1, -1):
            q, n, ids = scan.project(p, f[:, ::sign], x)
            np.testing.assert_allclose(q, expected)
            np.testing.assert_array_equal(ids, np.zeros(len(x), int))
            np.testing.assert_allclose(n, np.tile([0., 0., sign], (len(x), 1)))
        with self.assertRaises(ValueError):
            scan.project(p, f[:0], x)
        q, n, _ = scan.project(p, np.array([[0, 0, 1]]), x[:1])
        np.testing.assert_allclose(q, [[.4, 0., 0.]])
        np.testing.assert_array_equal(n, np.zeros((1, 3)))

    def test_nearest_triangle_and_translation(self):
        p = np.array([[0., 0., 0.], [2., 0., 0.], [0., 2., 0.]])
        p = np.vstack([p, p+[0., 0., 2.]])
        f = np.array([[0, 1, 2], [3, 4, 5]])
        x = np.array([[.2, .3, 1.9], [.2, .3, .1]])
        for offset in (np.zeros(3), np.array([4.5, -7., .9])):
            q, _, ids = scan.project(p+offset, f, x+offset)
            np.testing.assert_array_equal(ids, [1, 0])
            np.testing.assert_allclose(q-offset, [[.2, .3, 2.], [.2, .3, 0.]], atol=1e-14)

    def test_scan_transfer_pins_and_normal_direction(self):
        # The small ripple is sampled on a plane with an excluded outer border.
        x, y = np.meshgrid(np.arange(-17, 18, 2), np.arange(-17, 18, 2))
        p = np.column_stack((x.ravel(), y.ravel(), np.zeros(x.size)))
        i = np.arange(x.size).reshape(x.shape)[:-1, :-1].ravel()
        j = i+x.shape[1]
        f = np.vstack([np.column_stack((i, i+1, j+1)), np.column_stack((i, j+1, j))])
        n = scan.normals(p, f)
        exterior = (np.abs(p[:, :2]) < 17).all(axis=1).astype(float)
        donor = p.copy()
        donor[:, 2] = .45*np.sin(.38*p[:, 0])*np.cos(.51*p[:, 1])
        with self.assertRaisesRegex(ValueError, "coverage"):
            scan.register(donor, f, p, n, np.zeros(len(p), bool))
        np.testing.assert_allclose(scan.laplacian(p, f) @ np.ones(len(p)), 0., atol=1e-12)
        delta, report = scan.field((donor, f, {}), p, f, n, exterior)
        np.testing.assert_array_equal(delta[exterior == 0], 0.)
        np.testing.assert_array_equal(delta[:, :2], 0.)
        self.assertGreater(np.max(np.abs(delta[:, 2])), .01)
        self.assertLessEqual(np.max(np.abs(delta)), 1.65)
        self.assertGreaterEqual(report["valid_points"], 200)
        self.assertLess(report["projection_error_after_rms_mm"], report["projected_rms_mm"])


class TissueControls(unittest.TestCase):
    def test_complete_bounded_finite_parameters(self):
        for i in (0, 1):
            soft.limits({k: bound[i] for k, bound in soft.BOUNDS.items()})
        neutral = dict.fromkeys(soft.BOUNDS, 0.)
        soft.limits(neutral)
        for bad in ({}, dict(neutral, unknown=.2)):
            with self.assertRaises(ValueError):
                soft.limits(bad)
        for k, (lo, hi) in soft.BOUNDS.items():
            for value in (None, True, ".1", np.nan, np.inf, lo-.001, hi+.001):
                with self.subTest(k=k, value=value), self.assertRaises(ValueError):
                    soft.limits({**neutral, k: value})

    @staticmethod
    def chart(left, right):
        a = np.arange(48)*(2*np.pi/48)
        rim = np.array([0., -5., -8.])
        pos = rim+np.column_stack((9.+3.*np.cos(a), np.zeros_like(a), -3.*np.sin(a)))
        p = np.vstack([pos*[-1., 1., 1.], pos, [0., -5., -8.], [20., 15., -28.]])
        settings = dict(spacing=9., pitch_ratio=0., shear_ratio=0., half_width=3., half_length=3.)
        base = {v: dict(curve=np.full((2, 48), .2)) for v in ("base", "low")}
        ref = {v: dict(curve=.2+np.stack((left, right))) for v in base}
        return soft.mapped_columns(p, settings, ref, base, rim)

    def test_mirrored_rim_and_angular_band_limit(self):
        a = np.arange(48)*(2*np.pi/48)
        zero, signal = np.zeros_like(a), .01*np.cos(4*a)
        baseline, _ = self.chart(zero, zero)
        same, support = self.chart(signal, signal)
        uneven, _ = self.chart(-signal, signal)
        swapped, _ = self.chart(signal, -signal)
        high, _ = self.chart(.01*np.cos(5*a), .01*np.cos(5*a))
        np.testing.assert_array_equal(support[-2:], 0.)
        self.assertEqual(set(same), set(soft.BOUNDS)-{"scan", "curvature"})
        for values in same.values():
            self.assertTrue(np.isfinite(values).all())
            np.testing.assert_allclose(values[:48]*[-1, 1, 1], values[48:96], atol=1e-12)
        # Only rim-bound directions use the ring mask. The lateral and tip
        # tissue controls have separate smooth spatial supports.
        for name in ("asymmetry", "size", "spread", "eccentricity", "teardrop", "pinch",
                     "inferior", "curl", "lift", "skew", "roll"):
            np.testing.assert_array_equal(same[name][-2:], 0.)
        np.testing.assert_allclose(same["asymmetry"], 0., atol=1e-12)
        self.assertGreater(np.max(abs(same["teardrop"]-baseline["teardrop"])), .1)
        np.testing.assert_allclose(high["teardrop"], baseline["teardrop"], atol=1e-12)
        np.testing.assert_allclose(uneven["teardrop"], baseline["teardrop"], atol=1e-12)
        self.assertGreater(np.max(abs(uneven["asymmetry"])), .1)
        np.testing.assert_allclose(uneven["asymmetry"], -swapped["asymmetry"], atol=1e-12)

    def test_profile_residual_and_local_support(self):
        t = np.linspace(-1., 1., 65)
        span = 10.
        base = dict(curve=t*0., ruler_px=span*soft.SIDE/(1000.*soft.SPAN), turns_deg=[0.]*7)
        target = dict(base, curve=.06*t*t)
        centre = np.column_stack((t*0., -span*t, t*0.))
        p = np.vstack([centre, centre+[7., 0., 0.], centre+[0., 0., 6.]])
        neutral, _ = soft.curvature_delta(p, base, base)
        np.testing.assert_array_equal(neutral, 0.)
        delta, report = soft.curvature_delta(p, target, base)
        np.testing.assert_array_equal(delta[len(t):], 0.)
        np.testing.assert_array_equal(delta[:, 0], 0.)
        goal = -span*target["curve"]
        self.assertLess(np.linalg.norm(delta[:len(t), 2]-goal), np.linalg.norm(goal))
        self.assertGreater(report["peak_mm"], 0.)
        self.assertEqual(report["fitted_samples"], 81)

    def test_compound_cap_and_finite_guard(self):
        model = soft.Model.__new__(soft.Model)
        model.axes = {k: np.zeros((2, 3)) for k in soft.BOUNDS}
        model.p = np.zeros((2, 3))
        model.average = np.array([[0., 1.], [1., 0.]])
        model.fair = np.array([1., 0.])
        model.axes["tissue"][0, 0] = model.axes["scan"][0, 1] = 2.5
        params = dict.fromkeys(soft.BOUNDS, 0.)
        np.testing.assert_array_equal(model.displacement(params), 0.)
        np.testing.assert_allclose(model.displacement(dict(params, tissue=1.)), model.axes["tissue"])
        rounded = model.displacement(dict(params, tissue=1., fairing=1.))
        self.assertLess(rounded[0, 0], .1)
        np.testing.assert_array_equal(rounded[1], 0.)
        with self.assertRaisesRegex(ValueError, "displacement"):
            model.displacement(dict(params, tissue=1., scan=1.))
        model.axes["scan"][0, 1] = np.nan
        with self.assertRaisesRegex(ValueError, "displacement"):
            model.displacement(dict(params, scan=1.))

    def test_in_memory_seam_copies_and_normal_guard(self):
        model = soft.Model.__new__(soft.Model)
        model.p = np.array([[0., 0., 0.], [1., 0., 0.], [0., 1., 0.]])
        model.tri = np.array([[0, 1, 2]])
        model.inv = np.array([0, 1, 2, 1])  # UV copy of the moving vertex
        model.unique = np.arange(3)
        model.rows = np.arange(4)
        model.locked = np.array([0., 1., 0.])
        model.skin, model.average = np.zeros(3), np.eye(3)
        model.morph = np.zeros((1, 3, 3))
        model.morph[0, 2, 2] = .15
        model.n0 = [scan.normals(model.p+d, model.tri) for d in (0., model.morph[0])]
        model.axes = {k: np.zeros_like(model.p) for k in soft.BOUNDS}
        model.axes["tissue"][1, 2] = .25
        model.prim = dict(attributes=dict(POSITION=0, NORMAL=1), targets=[dict(NORMAL=2)])
        model.doc = dict(asset=dict(copyright="test"), accessors=[
            dict(bufferView=i, type="VEC3", count=4, componentType=5126) for i in range(3)],
            bufferViews=[dict(byteOffset=i*48) for i in range(3)])
        n, m = model.n0
        src = np.stack([model.p[model.inv]*.001, n[model.inv], (m-n)[model.inv]]).astype("<f4")
        model.bin = src.tobytes()
        controls = dict.fromkeys(soft.BOUNDS, 0.)
        model.original = b"original input bytes"
        self.assertEqual(model.build(controls), model.original)
        controls["tissue"] = 1.
        built = model.build(controls)
        offset = 28+struct.unpack_from("<I", built, 12)[0]
        out = np.frombuffer(built, "<f4", offset=offset).reshape(src.shape)
        np.testing.assert_array_equal(out[:, 1], out[:, 3])
        np.testing.assert_array_equal(out[:, [0, 2]], src[:, [0, 2]])
        self.assertAlmostEqual(float(out[0, 1, 2]), .00025)
        self.assertAlmostEqual(np.linalg.norm(out[1, 1]+out[2, 1]), 1., places=6)
        self.assertEqual(model.bin, src.tobytes())
        model.axes["tissue"][1] = [-2., 0., 0.]
        with self.assertRaisesRegex(ValueError, "deflection"):
            model.build(controls)


if __name__ == "__main__":
    unittest.main()

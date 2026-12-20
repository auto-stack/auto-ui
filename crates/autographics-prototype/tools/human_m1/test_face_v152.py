"""Check isolated skin controls and replay safety."""
import unittest

import numpy as np

from face_v152 import (PLAN, H, W, check, regions, tone, broad_normals, transfer_normal,
                       film_layer, pigment_detail)
from mv_measure import read_json

ANCHORS = np.array([[30, 36, -13], [18, -10, 0], [0, -35, 0], [0, -7, 17]])


class LayerTests(unittest.TestCase):
    def test_config_bounds(self):
        for cfg in read_json(PLAN)['skin'].values():
            check(cfg)
            for bad in [1.1, np.inf, np.nan, -.1, True, '0.85']:
                with self.assertRaises(ValueError):
                    check(dict(cfg, film=bad))
            with self.assertRaises(ValueError):
                check(dict(cfg, unknown=1))

    def test_dont_recolour_seams_or_neck(self):
        v = np.array([[3, -36, 3], [30, 36, -12], [8, -16, 5],
                      [0, -91, 0], [0, 48, -120], [-34, 27, -11], [34, 27, -11]])
        zones = regions(v, ANCHORS)
        a = np.full_like(v, .45, dtype=float)
        out = tone(a, zones, .8)
        np.testing.assert_array_equal(a[:5], out[:5])
        self.assertTrue(np.all(out[5] > a[5]))
        np.testing.assert_array_equal(out[5], out[6])

    def test_profile_with_existing_colour_gain(self):
        colour = np.full((3, 3), .47)
        unit = np.ones(3)
        zero = np.zeros(3)
        regions = (unit, unit, unit, unit, zero, zero, zero)
        np.testing.assert_array_equal(tone(colour, regions, .8, preserve_orbit=True), colour)
        self.assertTrue(np.all(tone(colour, regions, .8) > colour))
        cheeks = (unit, zero, zero, zero, unit, unit, unit)
        np.testing.assert_array_equal(tone(colour, cheeks, .65),
                                      tone(colour, cheeks, .65, preserve_orbit=True))

    def test_rotate_delta_preserves_interpolated_normal_length(self):
        rng = np.random.default_rng(152)
        old = np.tile([0., 0., 1.], (900, 1))
        new = np.tile([.1, 0., np.sqrt(.99)], (900, 1))
        a, b = rng.normal(0., .25, (2, 900, 3))
        x = transfer_normal(old, new, a)
        y = transfer_normal(old, new, b)
        for u, v in [(1., 0.), (.26, .41), (0., 0.)]:
            np.testing.assert_allclose(np.linalg.norm(old+u*a+v*b, axis=1),
                                       np.linalg.norm(new+u*x+v*y, axis=1), atol=1.e-8)

    def test_bilateral_excludes_backside(self):
        y, x = np.indices((25, 25))
        p = np.c_[x.ravel(), y.ravel(), np.zeros(x.size)]
        normal = np.tile([0., 0., 1.], (len(p), 1))
        normal[268] = [.35, 0., np.sqrt(1.-.35**2)]
        n = np.vstack([normal, -normal])
        changed = broad_normals(np.vstack([p, p+[0., 0., -.2]]), n, np.ones(len(n)))
        # Opposite sides closer than a voxel cancel their average normal.
        # With no compatible neighbouring voxels the filter must abstain.
        np.testing.assert_allclose(changed, n, atol=1.e-12)
        isolated = broad_normals(p, normal, np.ones(len(p)))
        self.assertLess(isolated[268, 0], normal[268, 0])
        self.assertLess(np.linalg.norm(normal-isolated, axis=1).max(), .121)
        self.assertTrue((changed[:len(p), 2] > 0.).all())
        self.assertTrue((changed[len(p):, 2] < 0.).all())
        self.assertLess(np.linalg.norm(n-changed, axis=1).max(), .121)

    def test_preserve_flat_pigment_and_contact(self):
        orm = np.full((1024, 1024, 4), [210, 124, 68, 150], dtype='u1')
        alb = np.full((2048, 2048, 4), 154, 'u1')
        xyz = np.broadcast_to([32., 14., -11.], (H, W, 3))
        valid = np.ones((H, W))
        self.assertEqual(pigment_detail(alb, xyz, valid, ANCHORS, .7), 0)
        prev = orm.copy()
        self.assertGreater(film_layer(orm, alb, xyz, valid, ANCHORS, .9), 0)
        np.testing.assert_array_equal(orm[493:566, 913:954], prev[493:566, 913:954])
        np.testing.assert_array_equal(orm[..., 0], prev[..., 0])
        np.testing.assert_array_equal(orm[:90, :95], prev[:90, :95])


if __name__ == '__main__':
    unittest.main()

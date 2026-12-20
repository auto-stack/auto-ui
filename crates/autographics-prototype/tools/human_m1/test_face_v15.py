"""Synthetic checks plus reference-free replay from local recipes when available."""
from hashlib import sha256
import unittest
import numpy as np

from bake import WORK
from face_v15 import (BASE, PLAN, UNIT, bounds, detail, refine, safe, split, weights)
from face_v15_capture import reconstruct
from face_v15_skin import pigment
from mv_measure import read_json


class Field(unittest.TestCase):
    def setUp(self):
        self.eyes = np.array([[-30., 30., -40.], [30., 30., -40.]])
        self.p = np.array([[-30., 30., -27.], [-28., 31., -27.],
                           [30., 30., -27.], [0., 0., 0.], [0., -160., -22.]])
        self.zeros = [0]*len(bounds())

    def test_exhaustive(self):
        y, x = np.mgrid[-100:101, -100:101]
        grid = np.stack([x, y, x*0], axis=-1)
        masks = [split(grid, i) for i in range(BASE['scan_split']['modulus'])]
        self.assertTrue((np.sum(masks, axis=0) == 1).all())
        for f in (-1, 5, False):
            with self.assertRaises(ValueError):
                split(grid, f)

    def test_rigid_socket_and_fixed_neck(self):
        ticks = [1000]*(len(self.zeros)-2)+[-500, 250]
        delta = detail(self.p, self.eyes, ticks)-self.p
        np.testing.assert_allclose(delta[:, 2], [-.5, -.5, .25, 1., 0.])
        np.testing.assert_array_equal(delta[:, :2], 0.)

    def test_reject_invalid_controls(self):
        for value in (1., True, 2001, -2001):
            with self.assertRaises(ValueError):
                detail(self.p, self.eyes, self.zeros[:-1]+[value])
        with self.assertRaises(ValueError):
            detail(self.p, self.eyes, self.zeros[:-1])
        with self.assertRaises(ValueError):
            weights(self.p, np.repeat(self.eyes[:1], 2, axis=0))

    def test_recover_opposite_socket_offsets(self):
        p = np.repeat(self.p[:3], 64, axis=0)
        dz = np.repeat([.45, .45, -.6], 64)
        ticks = refine(p, self.eyes, dz)
        np.testing.assert_allclose(ticks[-2:]*UNIT, [.45, -.6], atol=.011)

    def test_reject_unsafe_surface(self):
        data = dict(area_ratio=[.52, 1.8], reversals=0, max_shift_mm=18., globe_drift_mm=.0001)
        self.assertTrue(safe(data))
        for change in [dict(area_ratio=[.2, 2.]), dict(area_ratio=[1., 3.]),
                       dict(reversals=1), dict(max_shift_mm=23.), dict(globe_drift_mm=.001)]:
            self.assertFalse(safe(dict(data, **change)))

    def test_ignore_single_view_marks(self):
        mask = np.ones((25, 25))
        xyz = np.dstack([mask*28., mask*0., mask*-30.])
        plain = np.full((mask.size, 3), 170.)
        mark = plain.copy()
        mark[len(mark)//2] = 100.
        self.assertEqual(pigment(xyz, mask, [plain, plain, mark]), [])
        self.assertEqual(pigment(xyz, mask, [plain, mark, mark])[0][:2], [12, 12])


@unittest.skipUnless((WORK/'face-v15-lab/cameras.json').exists(), 'Local AGE study unavailable')
class Recipes(unittest.TestCase):
    def test_replay_without_scan_or_camera(self):
        lab = WORK/'face-v15-lab'
        rows = read_json(lab/'cameras.json')['views']
        for pose, case in PLAN['cases'].items():
            k = case['actor']
            base = (WORK/'face-v14-lab/actors'/k/'bare'/(k+'.glb')).read_bytes()
            result = reconstruct(base, read_json(lab/pose/'identity.at'), read_json(lab/pose/'look.at'))
            expected = {r['stages']['final']['glb_sha256'] for r in rows if r['pose'] == pose}
            self.assertEqual(expected, {sha256(result).hexdigest()})


if __name__ == '__main__':
    unittest.main()

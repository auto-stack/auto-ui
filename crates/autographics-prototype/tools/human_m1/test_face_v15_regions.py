"""Synthetic holdout tests. No registered captures or renderer required."""
import json
import unittest

import numpy as np

from face_v15_regions import measure


class Regions(unittest.TestCase):
    def setUp(self):
        y, x = np.mgrid[-100:101, -100:101]
        self.held = (x//8 + 3*(y//8)) % 5 == 2
        self.scan = np.dstack((x, y, -.005*(x*x + y*y)))
        self.grids = dict(scan=self.scan, v15=self.scan.copy())

    def test_translation_and_holdout(self):
        self.grids['v15'][:, :, 2] += 3.
        result = measure(self.grids, self.held)
        self.assertEqual(result, json.loads(json.dumps(result, allow_nan=False)))
        self.assertEqual(result['tip_xyz_mm']['scan'], [0, -1, -.005])
        model = result['models']['v15']
        np.testing.assert_allclose(model['tip_delta_xyz_mm'], [0, 0, 3])
        for key in ['orbit', 'cheek', 'plus45', 'minus45']:
            self.assertAlmostEqual(model[key]['absolute']['bias_mm'],
                                   3. if key in ('orbit', 'cheek') else 3./np.sqrt(2))
            self.assertAlmostEqual(model[key]['relative_to_tip']['mae_mm'], 0.)
        self.grids['v15'][~self.held] = np.nan
        self.assertEqual(measure(self.grids, self.held), result)

    def test_asymmetric_support(self):
        self.grids['v15'][:, 101:, 2] -= 1.
        model = measure(self.grids, self.held)['models']['v15']
        self.assertEqual(model['plus45']['absolute']['mae_mm'], 0.)
        self.assertAlmostEqual(model['minus45']['absolute']['bias_mm'], -1./np.sqrt(2))

    def test_shared_missing_data(self):
        self.grids['coarse'] = self.scan.copy()
        self.grids['coarse'][99, 100, 2] = np.nan
        result = measure(self.grids, self.held)
        self.assertEqual(result['coverage']['yaw_rows']['shared'], 63)
        for model in result['models'].values():
            self.assertIsNone(model['tip_delta_xyz_mm'])
            self.assertIsNone(model['orbit']['relative_to_tip'])
            self.assertEqual(model['cheek']['absolute']['mae_mm'], 0.)
        self.grids['coarse'][118:136, :, 2] = np.nan
        result = measure(self.grids, self.held)
        self.assertIsNone(result['models']['v15']['orbit']['absolute'])
        self.assertIsNone(result['models']['v15']['minus45']['absolute'])
        json.dumps(result, allow_nan=False)

    def test_no_held_and_frame_drift(self):
        result = measure(self.grids, np.zeros_like(self.held))
        self.assertIsNone(result['models']['v15']['cheek']['absolute'])
        self.grids['v15'][:, :, 0] += .1
        with self.assertRaises(ValueError):
            measure(self.grids, self.held)


if __name__ == '__main__':
    unittest.main()

"""Independent synthetic checks. No downloaded faces or AGE executable required."""
from pathlib import Path
from tempfile import TemporaryDirectory
import unittest
from unittest.mock import patch

import numpy as np

from face_v12_real import GROUPS
import face_v12_real as train
import face_v12_real_eval as ev


class IndependentMorphology(unittest.TestCase):
    def test_prior_reads_train_only_and_rejects_sparse_rays(self):
        cases = {key: (i, None, None) for i, key in enumerate(GROUPS['train'])}

        def raster(i, faces, extent):
            grid = np.full((161, 161, 3), float(i))
            if i < 5:
                grid[0, 0, 2] = np.nan
            return grid

        with patch.object(train, 'load_group', return_value=cases) as load, \
                patch.object(train, 'raster', side_effect=raster):
            data = train.prior.__wrapped__()
            load.assert_called_once_with(train.WORK / 'face-v6-donors', 'train')
        self.assertTrue(np.isnan(data['z'][0, 0]))
        self.assertEqual(data['n'][0, 0], 35)
        self.assertEqual(data['z'][80, 80], 19.5)
        self.assertFalse(data['z'].flags.writeable)

    def test_flat_surface_without_image_model(self):
        p = np.array([[-60., -60., -5.], [60., -60., -5.], [60., 60., -5.], [-60., 60., -5.]])
        faces = np.array([[0, 1, 2], [0, 2, 3]])
        with patch('face_observe._model', side_effect=AssertionError('Detector called')):
            stats = ev.measure(p, faces, ev.plan())
        for field in ('profile', 'cheek', 'orbit', 'chin'):
            np.testing.assert_allclose(stats[field], -5.)

    def test_excluded_people(self):
        cfg = ev.plan()
        selected = set(cfg['test'])
        self.assertEqual(len(selected), 16)
        self.assertFalse(selected.intersection(GROUPS['train'] + GROUPS['test']))
        self.assertFalse(selected.intersection(ev.protocol()['blind']))
        self.assertFalse(selected.intersection(ev.read_json(ev.HERE / 'face_v10_blind_confirm.at')['test']))

    def test_crossing_is_clipped_on_segment(self):
        # At y=0 the endpoints are (-2,-3) and (4,0) in xz, interpolating to
        # (0,-2) at the cut. Simply discarding the first point is wrong.
        p = np.array([[-4., -1., -6.], [8., -1., 0.], [0., 1., 0.]])
        axes = np.array([[-1., 0.], [1., 0.], [0., 1.]])
        for f in ([[0, 1, 2]], [[0, 2, 1]]):
            curve = ev.support(p, np.array(f), [0.], -2., axes)
            np.testing.assert_allclose(curve[:, 0], [0., 4., 0.], atol=1.e-10)

    def test_left_right_oblique_and_profile(self):
        cfg = ev.plan()
        axes = np.array(list(cfg['supports'].values()), float)
        axes /= np.linalg.norm(axes, axis=1)[:, None]
        p = np.array([[-3., -1., -1.], [3., -1., 1.], [0., 1., 1.]])
        f = np.array([[0, 1, 2]])
        a = ev.support(p, f, [0.], -48., axes)[:, 0]
        b = ev.support(p * [-1., 1., 1.], f, [0.], -48., axes)[:, 0]
        np.testing.assert_allclose(a, [1.5, 1.5, 1.5 / np.sqrt(2.), 2.5 / np.sqrt(2.), 1.])
        np.testing.assert_allclose(a, b[[1, 0, 3, 2, 4]])

    def test_common_support_and_no_self_pairs(self):
        reference = np.array([[1., 4., np.nan], [3., 6., 2.], [5., 8., 2.]])
        candidates = np.array([[3., np.nan, 2.], [8., 9., 2.]])
        summary, results, bands = ev.compare(reference, candidates)
        self.assertEqual((summary['common'], summary['requested']), (1, 3))
        self.assertAlmostEqual(summary['real_pair_mae'], 8. / 3.)
        self.assertEqual(results[0]['per_subject'], [2., 0., 2.])
        self.assertEqual(results[0]['within'], 1.)
        self.assertEqual(bands[1], [3.])
        self.assertAlmostEqual(results[1]['excess'], 3.4)

    def test_frozen_actors_required_before_read(self):
        with TemporaryDirectory() as tmp, patch.object(ev, 'ROOT', Path(tmp)), \
                patch.object(ev, 'freeze', return_value={'v11': dict(f1='a', m1='b')}), \
                patch.object(ev, 'digest', side_effect=['a', 'b', 'c', 'd', 'lock']):
            with patch.object(ev, 'collection') as fetch, self.assertRaisesRegex(ValueError, 'actors.json'):
                next(ev.meshes())
            fetch.assert_not_called()


if __name__ == '__main__':
    unittest.main()

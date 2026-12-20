"""Static optical chart tests. Registered integration is optional without local captures."""
import json
import unittest

import numpy as np

from bake import WORK
from face_v6_model import surface_component
from face_v8_calibration import raster
from face_v12_projection import mesh
import face_v15 as base
import face_v15_gaze as gaze
from mv_measure import read_json
from nose_v5_mesh import parse, channel
from verify_nose import _crosses


class Binocular(unittest.TestCase):
    def test_reject_controls(self):
        centers = np.array([[-32., 0., 0.], [32., 0., 0.]])
        for bad in ([0., np.nan, .9], [0., 0., -1.], [0., 15., 1.], [0.], [0., 0., 1.7]):
            with self.assertRaises(ValueError):
                gaze.fixation(centers, bad)

    def test_front_intersection(self):
        tri = np.array([[[-1., -1., 1.], [1., -1., 1.], [0., 1., 1.]]])
        inv = gaze.shell(np.concatenate([tri, -tri, 2*tri, 0*tri]))
        self.assertAlmostEqual(gaze.radius(inv, np.array([0., 0., 1.])), 2.)
        with self.assertRaises(ValueError):
            gaze.radius(inv, np.array([1., 0., 0.]))

    def test_shared_target(self):
        centers = np.array([[-30., 0., .5], [32., .5, -.5]])
        tri = np.array([[[-30., -25., 14.], [30., -25., 14.], [0., 25., 14.]]])
        shells = [gaze.shell(tri)]*2
        truth = [18., -6., gaze.PRIOR[2]]
        axes = gaze.unit(gaze.fixation(centers, truth)-centers)
        target = gaze.poles(centers, shells, axes)
        result = gaze.solve(centers, shells, lambda p: 5*(p-target))
        np.testing.assert_allclose(result, truth, atol=.00001)


def contacts(p, f, groups, points):
    """Count proper crossings (including concealed ones) and test center visibility."""
    head = surface_component(p, f, 520)[0]
    skin = p[f[head[f].all(1)]]
    hits = []
    for mask, point in zip(groups, points):
        eye_faces = f[mask[f].all(1)]
        eye = p[eye_faces]
        bounds = p[mask]
        lids = skin[((skin.min(1) <= bounds.max(0)) & (skin.max(1) >= bounds.min(0))).all(1)]
        pairs = _crosses(np.vstack([lids, eye]))
        kinds = (pairs < len(lids)).sum(1)
        # Check a 1 mm square through the optical axis at 0.1 mm pitch
        # against *all* triangles, including lash cards and tear strips.
        local = (p-point)*10.
        front = raster(local, f, 5)[..., 2]
        globe = raster(local, eye_faces, 5)[..., 2]
        blocked = np.count_nonzero((front > globe+.0001) | ~np.isfinite(globe))
        hits.append((int(np.sum(kinds == 1)), int(np.sum(kinds == 2)), int(blocked)))
    return hits


@unittest.skipUnless((WORK/'face-v14-lab/actors/f1/bare/f1.glb').exists() and
                     (WORK/'face-v9-lab/registered').exists() and (WORK/'nose-calibration').exists(),
                     'Needs the two registered local captures and historical AGE cache')
class NeutralReplay(unittest.TestCase):
    def test_registered(self):
        for pose, case in base.PLAN['cases'].items():
            with self.subTest(pose=pose):
                key = case['actor']
                folder = WORK/'face-v9-lab'/'registered'/pose
                rec = read_json(folder/'anchors.json')
                scan = np.load(folder/'scan.npy', allow_pickle=False)
                original = (WORK/'face-v14-lab'/'actors'/key/'bare'/(key+'.glb')).read_bytes()
                inputs = base.geometry(original, rec)
                anchors = base.anchors(WORK, rec, inputs[0])
                identity, _, _ = base.solve(inputs, anchors, rec, scan, 2)
                blob, _, _ = base.rebuild(original, identity)
                fit = gaze.fit(WORK, pose, blob)
                result = gaze.apply(blob, pose, json.loads(json.dumps(fit, allow_nan=False)))
                self.assertEqual(result, gaze.apply(blob, pose, fit))
                with self.assertRaises(ValueError):
                    gaze.apply(original, pose, fit)
                self.assertTrue(np.all(np.array(fit['after']['eye_means_px']) <
                                       np.array(fit['before']['eye_means_px'])))
                self.assertLess(fit['max_aim_error_mm'], .004)
                d, b = parse(blob)
                _, buf = parse(result)
                tex = d['meshes'][0]['primitives'][0]['attributes']['TEXCOORD_0']
                for i in range(len(d['accessors'])):
                    if i != tex:
                        np.testing.assert_array_equal(channel(d, b, i), channel(d, buf, i))
                _, f = mesh(result, key)
                p, c, axes, shells, _, streams = gaze.describe(result, pose)
                groups = streams[-1]
                changed = (channel(d, b, tex) != channel(d, buf, tex)).any(1)
                self.assertFalse((changed & ~np.logical_or.reduce(groups)).any())
                self.assertTrue(all(changed[g].any() for g in groups))
                stats = contacts(p, f, groups, gaze.poles(c, shells, axes))
                print(pose, 'skin-eye pairs, skin-skin pairs, hidden center rays / 121', stats)
                self.assertTrue(all(not self_hit and not blocked for _, self_hit, blocked in stats))


if __name__ == '__main__':
    unittest.main()

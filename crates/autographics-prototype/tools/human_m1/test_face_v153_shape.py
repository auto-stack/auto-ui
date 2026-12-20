"""Contract checks for camera, morph, orbit and material isolation."""
import json
import unittest

import numpy as np
from bake import WORK
from face_v11 import signed, TARGETS
from face_v12_projection import mesh
from face_v153 import scene, validate_prefix, old_groom, LAB, LIGHTS
from face_v153_shape import ACTORS, fields, LIMIT, move, PLAN, inputs, bake
from face_v152_capture import source
from mv_measure import read_json
from nose_v5_mesh import parse, channel


class Fields(unittest.TestCase):
    def test_bilateral_and_unaffected_rows(self):
        p = np.array([[61., 43., -26.], [12., -32., 8.], [55., -31., -50.],
                      [28., -19., -2.], [32., 35., -17.], [0., -210., -50.]])
        c = LIMIT*.59
        left = move(fields(p), c)
        right = move(fields(p*[-1., 1., 1.]), c)
        np.testing.assert_allclose(left*[-1., 1., 1.], right)
        np.testing.assert_array_equal(left[:, 1], 0.)
        np.testing.assert_array_equal(left[-1], 0.)
        np.testing.assert_allclose(left[-2], 0., atol=1.e-7)
        self.assertGreater(np.linalg.norm(left[0]), .5)

    def test_reject_controls(self):
        w = fields(np.ones((4, 3)))
        for invalid in ([True]*12, [-10.]*12, [np.nan]*12, [np.inf]*12, [0.]*13, []):
            with self.assertRaises(ValueError):
                move(w, invalid)
        np.testing.assert_array_equal(move(w, np.zeros_like(LIMIT)), 0.)

    def test_oral_plateau(self):
        x = np.linspace(-18., 18., 17)
        p = np.c_[x, np.full_like(x, -32.), np.zeros_like(x)]
        c = np.zeros_like(LIMIT)
        c[PLAN['axes'].index('mouth')] = 1.
        np.testing.assert_allclose(move(fields(p), c)[:, 2], 1.)


@unittest.skipUnless((WORK/LAB/'actors/m1/styled/model.json').is_file(), 'Needs the local AGE study')
class Replay(unittest.TestCase):
    def test_surfaces_and_controls(self):
        for k in ACTORS:
            root = WORK/LAB/'actors'/k
            old, prior, archive = inputs(WORK, k)
            recipe = read_json(root/'shape.at')
            original = old.read_bytes()
            result, metrics = bake(original, k, json.loads(json.dumps(recipe)))
            self.assertEqual(result, (root/'shape'/(k+'.glb')).read_bytes())
            self.assertLess(metrics['max_mm'], PLAN['max_shift_mm'])
            bad = dict(recipe, actor='m1' if k == 'f1' else 'f1')
            with self.assertRaises(ValueError):
                bake(original, k, bad)
            final = (root/'bare'/(k+'.glb')).read_bytes()
            self.assertEqual(signed(original, targets=len(TARGETS))['material'],
                             signed(final, targets=len(TARGETS))['material'])
            np.testing.assert_array_equal(mesh(result, k)[0], mesh(final, k)[0])
            a, b = parse(result)
            d, buf = parse(final)
            u, v = [doc['meshes'][0]['primitives'][0] for doc in (a, d)]
            for name, idx in u['attributes'].items():
                np.testing.assert_array_equal(channel(a, b, idx), channel(d, buf, v['attributes'][name]))
            for name, m, n in zip(TARGETS, u['targets'], v['targets']):
                if name not in ('blink', 'gaze', 'look_up', 'look_down'):
                    for field in m:
                        np.testing.assert_array_equal(channel(a, b, m[field]), channel(d, buf, n[field]))
            control = old_groom(prior.read_bytes(), final)
            self.assertEqual(control, (root/'control'/(k+'.glb')).read_bytes())
            validate_prefix(final, control)
            validate_prefix(final, (root/'styled'/(k+'.glb')).read_bytes())

    def test_light_rigs_and_mask_identity(self):
        for k in ACTORS:
            root = WORK/LAB/'actors'/k
            files = source(WORK, k)
            angle = read_json(root/'shape.at')['yaw']
            rigs = [scene(files, k, light, angle) for light in LIGHTS]
            self.assertEqual(len({json.dumps(r['environment']) for r in rigs}), 4)
            self.assertTrue(all(r['shots'][0] == rigs[0]['shots'][0] for r in rigs))
            self.assertIn('right45', [s['name'] for s in rigs[0]['shots']])
            tags = [read_json(root/m/'capture.json')['views']['studio']['frames']
                    for m in ('shape', 'bare')]
            for name in ('front', 'profile', 'angle'+str(angle)):
                self.assertEqual(tags[0][name], tags[1][name])
            self.assertNotEqual(tags[0]['blink']['png'], tags[1]['blink']['png'])


if __name__ == '__main__':
    unittest.main()

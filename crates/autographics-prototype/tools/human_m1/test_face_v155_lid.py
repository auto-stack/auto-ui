"""V15.5 lid reconstruction, immutable optical chart and closed-state regression."""
import unittest

import numpy as np

from bake import WORK
from face_v155_lid import (BLINK, CONFIG, TARGETS, apply, bake, channel, check,
                           masks, parse, read_json, readback)


class Controls(unittest.TestCase):
    def test_bad_controls(self):
        cfg = read_json(CONFIG)['f1']
        for delta in (dict(roll_mm=-.2), dict(crease=1.), dict(lower_mm=np.nan),
                      dict(arch_mm=2.), dict(fold_mm=True)):
            with self.assertRaises(ValueError):
                check(dict(cfg, **delta))

    def test_arc_preserves_globe_distance(self):
        p = np.array([[-3., 2., 12.], [5., -4., 11.], [0., 2., 15.]])
        q = p.copy()
        apply(q, np.arange(2), (np.array([.8, -.35]), np.zeros(2)))
        np.testing.assert_allclose(np.linalg.norm(p, axis=1), np.linalg.norm(q, axis=1))
        np.testing.assert_allclose(q[:2, 1], [2.8, -4.35])
        np.testing.assert_array_equal(q[2], p[2])


@unittest.skipUnless((WORK/'face-v15-4-lab/actors/f1/bare/f1.glb').exists(), 'Needs V15.4')
class LocalHeads(unittest.TestCase):
    def test_actor(self):
        for k in ('f1', 'm1'):
            with self.subTest(k=k):
                path = WORK/'face-v15-4-lab'/'actors'/k/'bare'/(k+'.glb')
                original = path.read_bytes()
                result, stats = bake(original, k)
                self.assertGreater(stats['vertices'], 1000)
                self.assertLess(stats['max_mm'], 1.5)
                for side in stats['eyes'].values():
                    for key in ('upper_arch_mm', 'lower_arch_mm'):
                        self.assertGreater(side['after'][key], side['before'][key])
                a, x = parse(original)
                b, y = parse(result)
                for key in ('meshes', 'nodes', 'animations', 'skins', 'textures', 'materials'):
                    self.assertEqual(a[key], b[key])
                pr = a['meshes'][0]['primitives'][0]
                eye, _ = masks(channel(a, x, pr['attributes']['TEXCOORD_0']))
                changed = {entry[name] for entry in [pr['attributes'], *pr['targets']]
                           for name in ('POSITION', 'NORMAL')}
                for i in range(len(a['accessors'])):
                    u, v = channel(a, x, i), channel(b, y, i)
                    self.assertTrue(np.isfinite(v).all())
                    if i in changed:
                        np.testing.assert_array_equal(u[eye], v[eye])
                    else:
                        np.testing.assert_array_equal(u, v)
                for img in a['images']:
                    idx = img['bufferView']
                    def pixels(doc, data):
                        view = doc['bufferViews'][idx]
                        start = view.get('byteOffset', 0)
                        return data[start:start+view['byteLength']]
                    self.assertEqual(pixels(a, x), pixels(b, y))
                p, m, _, _ = readback(original, k, names=TARGETS)
                q, n, _, _ = readback(result, k, names=TARGETS)
                error = np.linalg.norm((p+m[BLINK])-(q+n[BLINK]), axis=1)
                self.assertLess(error.max(), 1.e-5)
                np.testing.assert_array_equal(q[p[:, 1] < 4.], p[p[:, 1] < 4.])


if __name__ == '__main__':
    unittest.main()

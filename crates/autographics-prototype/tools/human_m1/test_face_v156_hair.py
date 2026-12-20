"""Groom invariants on generated skulls and optional frozen V15.5 controls."""
import unittest

import numpy as np

from bake import WORK
from face_v10_hair import TILE
from face_v11_runtime import face_rows
from face_v12_runtime import atlas
from face_v156_hair import SPEC, fiber, Scalp, bake, check, groom, unit
from face_v153_stability import tile_changes
from face_v11_skin import read_texture
from mv_measure import read_json
from nose_v5_mesh import parse, channel

PRIOR = WORK/'face-v15-5-lab/actors'


class Guides(unittest.TestCase):
    @classmethod
    def setUpClass(cls):
        cls.config = read_json(SPEC)
        hull = unit(np.random.default_rng(153).normal(size=(820, 3)))*[75., 101., 92.]
        cls.heads = {'f1': hull+[0., 52., -87.], 'm1': hull+[0., 52., -100.]}

    def test_configuration(self):
        self.assertEqual(self.config['version'],'15.6')
        for k in self.heads:
            c = self.config[k]
            check(c)
            for option in (dict(tip_fade=True),dict(bundle_mm=.0),dict(return_mm=5.),dict(free=True), dict(fade=False), dict(crest_mm=32.), dict(sweep_mm=True), dict(wave_mm=np.nan),
                           dict(strand_mm=80), dict(root_mm=-.1), dict(seed=-1)):
                with self.assertRaises(ValueError):
                    check(dict(c, **option))
            with self.assertRaises(ValueError):
                bake(b'', k, level='unknown')

    def test_scalp_and_divide(self):
        for k, p in self.heads.items():
            scalp = Scalp(p, k, self.config[k])
            edge = scalp.hairline(np.linspace(-np.pi, np.pi, 1801))
            self.assertAlmostEqual(edge[0], edge[-1], places=9)
            self.assertLess(np.abs(np.diff(edge)).max(), .01)
            rays = scalp.divide(np.linspace(.0, 1., 121))
            np.testing.assert_allclose(np.linalg.norm(rays, axis=1), 1.)
            self.assertGreater(np.ptp(rays[:, 0]), .032)
            self.assertTrue(np.all(np.diff(rays[:, 2]) < 0.))

    def test_tiers_winding_and_guarded_tile(self):
        for k, p in self.heads.items():
            sizes = []
            for level in ('full', 'medium'):
                hair = groom(p, k, self.config[k], level)
                q, f, n, tint, uv = hair.finish()
                self.assertTrue({'shadow', 'part', 'parting', 'follicles', 'wisps', 'temple_base', 'rim', 'taper',
                                 'temple_veil', 'filaments', 'locks'} <= hair.counts.keys())
                self.assertEqual(('knot' in hair.counts), k == 'f1')
                self.assertEqual(('tendrils_wisp' in hair.counts), k == 'f1')
                self.assertEqual(('children' in hair.counts), level == 'full')
                self.assertEqual(('halo' in hair.counts), level == 'full')
                self.assertEqual(sum(hair.counts.values()), len(f))
                self.assertTrue(np.isfinite(q).all() and (tint > 0.).all() and (tint <= 1.).all())
                self.assertTrue(((uv*2048. > TILE[:2]) & (uv*2048. < TILE[2:])).all())
                np.testing.assert_allclose(np.linalg.norm(n, axis=1), 1.)
                np.testing.assert_array_equal(np.unique(f), np.arange(len(q)))
                a, b, c = q[f].transpose(1, 0, 2)
                area = np.cross(b-a, c-a)
                self.assertGreater(np.linalg.norm(area, axis=1).min(), 2.e-5)
                self.assertTrue(((area*n[f].sum(1)).sum(1) >= -1.e-9).all())
                sizes.append(len(f))
            self.assertLess(sizes[1], .35*sizes[0])

    def test_seeded_replay(self):
        p = self.heads['f1']
        cfg = self.config['f1']
        model = groom(p, 'f1', cfg, 'medium').finish()
        for a, b in zip(model, groom(p, 'f1', cfg, 'medium').finish()):
            np.testing.assert_array_equal(a, b)
        other = groom(p, 'f1', dict(cfg, seed=1234), 'medium').finish()
        self.assertGreater(np.abs(other[0]-model[0]).max(), .5)


@unittest.skipUnless(all((PRIOR/k/group/(k+'.glb')).is_file()
                         for k in ('f1', 'm1') for group in ('bare', 'styled')),
                     'Frozen V15.5 heads unavailable')
class Registered(unittest.TestCase):
    def test_material_animation_and_binding(self):
        for k in ('f1', 'm1'):
            source = (PRIOR/k/'bare'/(k+'.glb')).read_bytes()
            out, result = bake(source, k)
            face_rows(source, out)
            self.assertEqual(atlas(out), atlas((PRIOR/k/'styled'/(k+'.glb')).read_bytes()))
            d, buf = parse(out)
            textured = fiber(out, k)
            face_rows(source, textured)
            td, tb = parse(textured)
            with self.assertRaises(ValueError):
                fiber(textured,k)
            for idx in range(len(d['accessors'])):
                np.testing.assert_array_equal(channel(d,buf,idx),channel(td,tb,idx))
            self.assertEqual(td['materials'], d['materials'])
            for idx in (0, 1, 2):
                count = tile_changes(read_texture(d, buf, idx), read_texture(td, tb, idx), idx)
                self.assertEqual(count > 0, idx != 1)
            self.assertEqual(d['materials'], parse(source)[0]['materials'])
            self.assertTrue(d['materials'][0]['extras']['age_cornea_v2'])
            n = result['vertices']
            a = d['meshes'][0]['primitives'][0]['attributes']
            self.assertTrue((channel(d, buf, a['JOINTS_0'])[-n:] == [0, 1, 0, 0]).all())
            self.assertTrue((channel(d, buf, a['WEIGHTS_0'])[-n:] == [0., 1., 0., 0.]).all())


if __name__ == '__main__':
    unittest.main()

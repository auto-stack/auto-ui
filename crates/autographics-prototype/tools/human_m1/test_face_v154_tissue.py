"""Tissue isolation and paired scan acceptance checks."""
import unittest
import numpy as np

from bake import WORK
from face_v10_motion import marks
from face_v11 import signed
from face_v154_tissue import bake
from face_v154_gate import ACTORS, MEAN_LIMIT, PERSON_LIMIT, limits
from nose_v5_mesh import parse, channel


class Limits(unittest.TestCase):
    def test_mean_failure(self):
        baseline = np.ones(16)
        self.assertFalse(limits(baseline, baseline+MEAN_LIMIT+.0001)['passed'])
        result = limits(baseline,baseline+MEAN_LIMIT)
        self.assertTrue(result['passed'])
        self.assertEqual(result['worse'], 16)

    def test_worst_person_failure_even_as_mean_improves(self):
        baseline = np.ones(16)
        new = baseline-.2
        new[3] = 1.+PERSON_LIMIT+.0001
        result = limits(baseline,new)
        self.assertFalse(result['passed'])
        self.assertLess(result['delta'],0.)
        self.assertEqual(result['improved'],15)
        self.assertEqual(result['worse'],1)

    def test_invalid_samples(self):
        for bad in [np.ones(15), np.full(16,np.nan), np.ones((16,1))]:
            with self.assertRaises(ValueError):
                limits(np.ones(16),bad)

    def test_reject_wrong_source(self):
        with self.assertRaises(ValueError):
            bake(b'unknown','f1')


def source(k):
    return WORK/'face-v15-3-lab/final'/k/'bare'/(k+'.glb')


@unittest.skipUnless(all(source(k).exists() for k in ACTORS), 'Local V15.3 archive required')
class Tissue(unittest.TestCase):
    def test_unchanged_material_and_morph_positions(self):
        for k in ACTORS:
            with self.subTest(actor=k):
                original = source(k).read_bytes()
                result, meta = bake(original,k)
                self.assertEqual(meta['poses'],14)
                self.assertGreater(meta['changed'],3500)
                self.assertLess(meta['max_mm'],1.15)
                self.assertEqual(signed(original)['material'],signed(result)['material'])
                a, b = parse(original)
                d, data = parse(result)
                self.assertEqual(a['meshes'],d['meshes'])
                self.assertEqual(a['animations'],d['animations'])
                pr = a['meshes'][0]['primitives'][0]
                attr = pr['attributes']
                allowed = {attr['POSITION'],attr['NORMAL'],*(r['NORMAL'] for r in pr['targets'])}
                for i in set(range(len(a['accessors'])))-allowed:
                    np.testing.assert_array_equal(channel(a,b,i), channel(d,data,i))
                old = channel(a,b,attr['POSITION'])
                new = channel(d,data,attr['POSITION'])
                np.testing.assert_array_equal(old[:,:2],new[:,:2])
                for name,i in marks().items():
                    if name.startswith(('tip','inner','outer','lip','upper','lower','mouth')):
                        np.testing.assert_array_equal(old[i],new[i])


if __name__ == '__main__':
    unittest.main()

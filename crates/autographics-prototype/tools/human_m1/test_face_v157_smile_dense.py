"""Dense transfer guardrails, with optional local AST/AGE integration checks."""
from unittest import TestCase, skipUnless

import numpy as np

from face_v156 import folder
from face_v157_smile_dense import BANK, PLAN, bake, check, filter_field, measure


class DenseSmile(TestCase):
    def test_safe_smoothing(self):
        check(PLAN['f1'])
        for invalid in [True, .1, np.inf, 100]:
            with self.assertRaises(ValueError):
                check(dict(PLAN['m1'],falloff=invalid))

    def test_normalized_volume(self):
        # A constant vector should survive density changes and duplicate samples.
        points=np.array([[21.,-24.,-19.]]*3+[[22.,-21.,-21.],[24.,-22.,-19.]])
        ids=np.arange(len(points))
        field=np.tile([.01,1.32,-.29],(len(points),1))
        result=filter_field(points,ids,field,ids,3.)
        np.testing.assert_allclose(result,field,atol=1.e-10)

    @skipUnless(all((folder(k,'skin')/(k+'.glb')).exists() and
                    (BANK/k/(k+'.glb')).exists() for k in ('f1','m1')), 'No local V15.6 lab')
    def test_motion(self):
        for k in ('f1','m1'):
            with self.subTest(actor=k):
                src=(folder(k,'skin')/(k+'.glb')).read_bytes()
                dst,stats=bake(src,k)
                self.assertEqual(stats['flips'],0)
                self.assertGreater(stats['min_projected'],0.)
                score=measure(k,dict(old=src,new=dst))
                self.assertGreater(score['area_mm2'],500.)
                models=score['models']
                self.assertLess(models['new']['error'],models['old']['error'])
                self.assertTrue(np.all(np.array(models['new']['axes']) < models['old']['axes']))

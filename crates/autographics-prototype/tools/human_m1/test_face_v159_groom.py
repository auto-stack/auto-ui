"""V15.9 material recipe and transfer invariants without GLBs or a GPU."""
import unittest
import numpy as np
from face_v159_groom import coverage, dermis, settings


class GroomTests(unittest.TestCase):
    def test_controls(self):
        for k in ('f1','m1'):
            for group in ('hair','skin'):
                cfg=settings(k,group,None)
                self.assertEqual(settings(k,group,cfg),cfg)
                for bad in ({},dict(cfg,actor=k),dict(cfg,**{min(cfg):True})):
                    with self.assertRaises(ValueError):
                        settings(k,group,bad)
        for group,control in [('skin',dict(seed=1.2)),('skin',dict(seed=2**32)),
                              ('hair',dict(ripple=np.inf)),('hair',dict(lift=np.nan)),
                              ('hair',dict(sheen=-.1)),('skin',dict(detail=1.01))]:
            with self.assertRaises(ValueError):
                settings('f1',group,dict(settings('f1',group,None),**control))
        with self.assertRaises(ValueError):
            settings('x','hair',None)

    def test_eye_mouth_rear_exclusion(self):
        xyz=np.array([[31,20,5],[-31,20,5],[0,-30,3],[24,-30,3],
                      [37,-8,-71],[37,-8,0],[-37,-8,0]],float)
        mask,cheek=coverage(xyz[:,None],20.,-30.)
        np.testing.assert_array_equal(mask[:5],0.)
        np.testing.assert_array_equal(mask[5:],1.)
        np.testing.assert_array_equal(cheek[5:],1.)

    def test_fixed_seed_and_invalid_texels(self):
        xyz=np.zeros((32,30,3))
        xyz[:]=[37.,-8.,0.]
        valid=np.indices(xyz.shape[:2])[0]%2==0
        cfg=settings('m1','skin',None)
        def project(c):
            return dermis((xyz,valid),20.,-30.,c)
        base=project(cfg)
        np.testing.assert_array_equal(base[0],valid)
        a,b=project(dict(cfg)),project(dict(cfg,seed=cfg['seed']+1))
        for i in (1,2):
            np.testing.assert_array_equal(base[i],a[i])
            self.assertGreater(np.std(base[i]-b[i]),.1)
        zero=project(dict.fromkeys(cfg,0))
        np.testing.assert_array_equal(zero[1],0.)
        np.testing.assert_array_equal(zero[2],0.)

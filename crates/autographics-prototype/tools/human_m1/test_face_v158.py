"""Small solver and identity safety fixtures. No rendering or scans required."""
import unittest

import numpy as np

from face_v158 import rebuild,folder
from face_v158_joint import check,apply,modes,BOUND,PLAN
from face_v158_skin import pattern,GAINS


class JointTests(unittest.TestCase):
    def test_support(self):
        p=np.array([[0.,0.,0.],[2.,-58.,-18.],[0.,-98.,-20.],[66.,-50.,-20.],[5.,-50.,-84.]])
        v=apply(p,BOUND)
        self.assertGreater(np.linalg.norm(v[1]),.1)
        np.testing.assert_array_equal(v[[0,2,3,4]],0.)
        np.testing.assert_array_equal(apply(p,BOUND*0.),0.)

    def test_symmetry_and_continuity(self):
        rng=np.random.default_rng(12)
        p=rng.uniform([-54.,-72.,-54.],[54.,-15.,-10.],(250,3))
        a=apply(p,BOUND*.35)
        reflect=np.array([-1.,1.,1.])
        np.testing.assert_allclose(apply(p*reflect,BOUND*.35),a*reflect)
        self.assertLess(abs(apply(p+1.e-6,BOUND*.35)-a).max(),2.e-6)
        np.testing.assert_allclose(modes(p)@BOUND*.35,a,atol=1.e-12)

    def test_bounds(self):
        base=PLAN['f1']['joint']
        check(base)
        for c in [dict(shape=3),dict(motion=float('nan')),dict(ridge=0),dict(contour=0,shape=0),dict(tip=1)]:
            with self.assertRaises(ValueError): check(dict(base,**c))
        with self.assertRaises(ValueError): folder('../f1','styled')
        with self.assertRaises(ValueError): next(rebuild({'version':'15.8','actor':'f1'}))

    def test_skin_masks(self):
        xyz=np.empty((32,32,3))
        xyz[:]=[32.,4.,-18.]
        mask=np.ones((32,32))
        mask[0]=0.
        cfg=dict(seed=7,**{n:.43 for n in GAINS})
        result=pattern((xyz,mask),30.,-24.,cfg)
        np.testing.assert_array_equal(result[0][0],0.)
        self.assertTrue(result[0][8].all())
        for a,b in zip(result,pattern((xyz,mask),30.,-24.,cfg)):
            np.testing.assert_array_equal(a,b)
        self.assertGreater(result[1].std(),.001)
        with self.assertRaises(ValueError): pattern((xyz,mask),30.,-24.,dict(cfg,seed=True))

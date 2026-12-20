"""V15.5 shape, projection and local acceptance tests without scan downloads."""
import unittest
import numpy as np

from face_v155_basis import factors, reconstruct, fit, GROUPS, ANCHORS
from face_v155_base import check, PLAN, warp_depth, register
from face_v155_gate import MEAN_LIMIT, PERSON_LIMIT
from face_v155_identity import shell
from nose_v5_mesh import parse,channel


class Foundation(unittest.TestCase):
    def test_holdout(self):
        self.assertEqual(len(set(GROUPS['train'])),40)
        self.assertEqual(len(set(GROUPS['test'])),8)
        self.assertFalse(set(GROUPS['test']) & set(GROUPS['train']))
        self.assertEqual(len(set(ANCHORS)),22)
        self.assertEqual((MEAN_LIMIT,PERSON_LIMIT),(.01,.05))

    def test_low_rank(self):
        rng=np.random.default_rng(155)
        x=rng.standard_normal((30,3))@rng.standard_normal((3,180))
        mean,modes,share=factors(x.reshape(30,60,3),3)
        self.assertAlmostEqual(share,1.)
        c=[.3,-.9,.8]
        q=reconstruct(mean,modes,c)
        estimated=fit(mean[:22],modes[:,:22],q[:22],ridge=.00001)
        np.testing.assert_allclose(estimated,c,atol=1.e-4)
        np.testing.assert_allclose(reconstruct(mean,modes,estimated)[22:],q[22:],atol=.001)
        for row in modes.reshape(3,-1):
            self.assertGreater(row[abs(row).argmax()],0.)

    def test_bounds(self):
        x=np.ones((10,3))
        modes=np.ones((2,10,3))
        for c in ([1.], [2.1,0.], [0.,np.nan], [True,False], ['1','2']):
            with self.assertRaises(ValueError):
                reconstruct(x,modes,c)
        with self.assertRaises(ValueError):
            factors(np.ones((20,5,3)))
        for key,value in [('scan',1.1),('identity',True),('orbit',np.nan),('local',1)]:
            with self.assertRaises(ValueError):
                check(dict(PLAN['f1'],**{key:value}))

    def test_depth_missing_is_not_zero(self):
        data=np.full((321,321),14.)
        data[160,160]=np.nan
        q=warp_depth(data,np.array([[0.,0.],[.5,.5],[83.,0.]]))
        self.assertTrue(np.isnan(q[[0,2]]).all())
        self.assertEqual(q[1],14.)

    def test_registration(self):
        xy=np.random.default_rng(155).normal(size=(24,2))*15.
        np.testing.assert_allclose(register(xy,xy,xy),xy,atol=1.e-5)
        np.testing.assert_allclose(register(xy,xy,xy+[25.,2.]),xy+[12.,2.],atol=1.e-5)

    def test_statistical_shell(self):
        f=np.array([[0,1,2]],dtype=np.int32)
        x=np.array([[0.,0.,0.],[.01,0.,0.],[0.,.01,0.]])
        doc,buf=parse(shell(x,f,'f1'))
        np.testing.assert_allclose(channel(doc,buf,0),x)
        np.testing.assert_allclose(channel(doc,buf,1)[:,2],1.)
        self.assertEqual(doc['nodes'][0]['name'],'f1')


if __name__=='__main__':
    unittest.main()

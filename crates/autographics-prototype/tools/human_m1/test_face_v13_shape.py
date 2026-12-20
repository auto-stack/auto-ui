"""Synthetic tests for polar shape inference, masking, registration and evidence."""
import unittest
import numpy as np
from face_v13_shape import (polar,register,displacement,factors,infer,YS,AZ,
                            CONFIG,read_json,chart)
from face_v13_basis_check import prediction


class StatisticalSurface(unittest.TestCase):
    def setUp(self):
        self.y,self.x=np.broadcast_arrays(YS[:,None],AZ)
        self.observed=65.+self.y*.02+.03*self.x
        self.direction=np.cos(self.y/50.)+.2*np.sin(self.x/34.)

    def dataset(self):
        return self.observed+np.arange(-6,7)[:,None,None]*self.direction

    def test_polar(self):
        q=np.array([[0.,0.,0.],[74.,1.,0.],[-74.,-1.,0.]])
        np.testing.assert_allclose(polar(q),[[0,0,74],[45,1,74*2**.5],[-45,-1,74*2**.5]])
        u=np.arange(-84,85,2)
        y,a=np.meshgrid([-66,60],np.radians(u))
        p=np.stack([70*np.sin(a),y,70*np.cos(a)-74],axis=-1).reshape(-1,3)
        tri=np.array([[i,i+1,i+2] for i in range(len(p)-2)])
        np.testing.assert_allclose(chart(p,tri),70.,atol=1.e-9)

    def test_support_and_bound(self):
        data=self.dataset()
        data[:2,5:12,:]=np.nan
        model=factors(data,rank=1)
        self.assertFalse(model['valid'][7].any())
        self.assertTrue(model['valid'][14].all())
        self.assertAlmostEqual(model['explained'],1.)
        _,_,c=infer(model,self.observed+40*self.direction,1.,1.)
        self.assertLessEqual(max(abs(c)),2.)
        with self.assertRaises(ValueError):
            infer(model,self.observed,1.,1.,override=[3.])

    def test_masked_prediction(self):
        a=self.dataset()
        region=(self.y>=-20)&(self.y<3)&(self.x>33)&(self.x<=60)
        sample=self.observed+2*self.direction
        model=factors(a,1)
        r=prediction(model,a,sample,region)
        self.assertLess(r['conditional'],r['mean']*.15)
        # Perturbing the masked band must not change the recovered coefficients.
        d=sample.copy()
        d[region]=np.nan
        _,_,first=infer(model,d,1.,1.)
        sample[region]+=50
        sample[region]=np.nan
        np.testing.assert_array_equal(first,infer(model,sample,1.,1.)[2])

    def test_symmetric_protection(self):
        q=np.array([[43,-9,-32],[-43,-9,-32],[31,44,-22],[0,0,0],[43,-9,-32]])
        delta=displacement(q,np.array([1,1,1,1,0],bool),self.observed,self.x>=0,read_json(CONFIG)['m1'])
        self.assertGreater(delta[0,0],0.)
        np.testing.assert_allclose(delta[1],delta[0]*[-1.,1.,1.])
        self.assertFalse(delta[2:].any())

    def test_rigid_inserts_and_spatial_limits(self):
        p=np.array([[0.,-30.,-20.],[5.,-19.,-12.],[34.,38.,-24.],[36.,34.,-38.],
                    [0.,0.,-127.],[0.,105.,-53.]])
        np.testing.assert_allclose(register(p,{'upper_z':-1.,'lower_z':-2.}),[-2,-2,-1,-1,0,0])
        with self.assertRaises(ValueError):
            register(p,{'lower_z':4.,'upper_z':1.})


if __name__=='__main__':
    unittest.main()

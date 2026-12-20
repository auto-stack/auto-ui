"""Synthetic checks for blocked, area-weighted external evaluation."""
import unittest
import numpy as np

from face_v6_external import (CONTROLS,NAMES,aggregate,bins,measure,outside,params,
                              sample_surface)
from face_v6_model import check


def grid():
    x,y=np.meshgrid(np.arange(-40.,41.),np.arange(-43.,19.))
    p=np.c_[x.ravel(),y.ravel(),np.zeros(x.size)]
    cells=np.arange(x.size).reshape(x.shape)[:-1,:-1].ravel()
    stride=x.shape[1]
    f=np.r_[np.c_[cells,cells+1,cells+stride],np.c_[cells+1,cells+1+stride,cells+stride]]
    return p,f


class ExternalValidation(unittest.TestCase):
    def test_hidden_mutation_cannot_change_fit_inputs(self):
        p,f=grid()
        train,test,info=sample_surface(p,f)
        x,y,_=p.T
        p[(abs(x)>18)&(abs(x)<33)&(y>-26)&(y<-12),2]=-1.
        again,hidden,changed=sample_surface(p,f)
        self.assertEqual(info["observed_area"],changed["observed_area"])
        for a,b in zip(train,again):
            np.testing.assert_array_equal(a,b)
        self.assertFalse(np.array_equal(test[0],hidden[0]))
        self.assertAlmostEqual(info["hidden_area"],2*15*14)

    def test_reject_a_bridge_with_all_three_corners_outside(self):
        t=np.asarray([[[16.,-20.,2.],[36.,-20.,1.],[30.,-10.,1.]]])
        self.assertFalse(outside(t,0.).any())
        t[:,:,0]*=-1.
        self.assertFalse(outside(t,0.).any())
        t[:,:,1]+=22.
        self.assertTrue(outside(t,0.).all())

    def test_triangle_area_and_surface_metric(self):
        p,f=grid()
        a,n,w=bins(p[f],1.9)
        self.assertAlmostEqual(w.sum(),80*61)
        np.testing.assert_allclose(n[:,2],1.)
        q=np.array([[0.,0.,1.],[2.,3.,2.]])
        stats=measure(p,f,q,np.array([3.,1.]))
        self.assertAlmostEqual(stats["area_rms_mm"],np.sqrt(7./4.))
        self.assertAlmostEqual(stats["within_1mm_area_fraction"],.75)
        with self.assertRaises(ValueError):
            bins(p[f],0.)

    def test_neutral_axes_and_regression_preservation(self):
        self.assertEqual(len(CONTROLS),11)
        check(params(np.zeros(len(CONTROLS))))
        cases={}
        for i,d in enumerate((.2,1.5)):
            cases[str(i)]=dict(recipients={"test":{
                k:{r:dict(area_rms_mm=t) for r in ("observed","hidden","fold_band","cheek_band")}
                for k,t in zip(NAMES,(1.,.8,d))}})
        s=aggregate(cases)["hidden"]
        self.assertEqual(s["improved"],1)
        self.assertEqual(s["worse"],1)
        self.assertAlmostEqual(s["mean_area_rms_mm"]["v6_fit"],.85)


if __name__=="__main__":
    unittest.main()

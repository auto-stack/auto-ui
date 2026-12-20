"""Contracts for contact finishing, statistical controls and identity isolation."""
import unittest

import numpy as np

from face_v6_model import BOUNDS,PRIOR,check,population_controls,surface_component
from face_v6_finish import correction,area_vector
from face_v6_stats import areas,regress,predict,align,rigid,partitions,OBS,LM
from mv_measure import read_json


class FaceTest(unittest.TestCase):
    def test_bounds(self):
        recipe=read_json(PRIOR)
        for key,base in recipe["controls"].items():
            v={**base,**recipe["fit"][key]}
            check(v)
            for k,(_,hi) in BOUNDS.items():
                for bad in (hi+1.,False,float("nan")):
                    with self.assertRaises(ValueError):
                        check({**v,k:bad})
            with self.assertRaises(ValueError):
                check({**v,"extra":0.})

    def test_population(self):
        source=dict(train_count=40,ratios=dict(cupid_alar=[0,.35],philtrum_alar=[0,.35],mouth_alar=[0,1.3]),
                    motion_amplitude=dict(upper_lip=1.,alar_base=4.,fold=.2,cheek=.86,philtrum=1.))
        self.assertEqual(population_controls(source),dict(arch=1.,length=1.,span=1.,alar=1.35,cheek=.86,fold=.7,center=1.))
        with self.assertRaises(ValueError):
            population_controls(dict(source,train_count=0))

    def test_sliver_and_weld(self):
        p=np.array([[0.,0,0],[1.,0,0],[.5,.008,0],[.5,.008,0],[9.,9.,9.]])
        f=np.array([[0,1,2]])
        head,_,w=surface_component(p,f,0)
        self.assertEqual(head.tolist(),[True,True,True,True,False])
        q=p.copy()
        q[2:4,1]=-.002
        delta=correction(p,f,q,w)
        np.testing.assert_array_equal(delta[2],delta[3])
        np.testing.assert_allclose(area_vector(q+delta,f),.6*area_vector(p,f))
        np.testing.assert_array_equal(correction(p,f,p,w),np.zeros_like(p))
        q[2,1]=-.06
        with self.assertRaises(ValueError):
            correction(p,f,q,w)

    def test_rigid_and_motion(self):
        v=np.array([[1.,1,0],[0,1,0],[0,0,-2],[0,0,2],[3,2,1]])
        base=v@np.array([[0.,1,0],[-1.,0,0],[0,0,1]])+5
        q=base.copy()+3
        q[-1,1]+=2.
        p,d=align(base,q,v,np.arange(4))
        np.testing.assert_allclose(p,v,atol=1e-9)
        np.testing.assert_allclose(d[-1],[2.,0.,0.],atol=1e-9)
        with self.assertRaises(ValueError):
            rigid(v*0,v)
        R,_=rigid(-v,v)
        self.assertAlmostEqual(np.linalg.det(R),1.)

    def test_area_and_training(self):
        v=np.array([[0.,0,0],[1,0,0],[0,2,0],[0,0,3]])
        self.assertAlmostEqual(areas(v,np.array([[0,1,2],[0,2,3]])).sum(),4.)
        x=np.arange(-20.,20.).reshape(40,1)
        fit=regress(x,2*x)
        self.assertLess(abs(predict(fit,np.array([5.]))[0]-10.),4.)
        np.testing.assert_array_equal(predict(fit,np.array([5.e3])),predict(fit,np.array([1.e5])))

    def test_observed_not_in_target(self):
        p=np.full((max(LM.values())+51,3),4000.)
        for i,idx in enumerate(LM.values()):
            p[idx]=[i*28.,0.,0.]
        for i,key in enumerate(("alar_base_pos","fold_pos","upper_lip","philtrum","cheek_pos")):
            p[-50+10*i:-41+10*i]=p[LM[key]]+.1
        labels=partitions(p)
        self.assertTrue((labels[OBS]<0).all())
        self.assertEqual(set(labels),set(range(-1,5)))


if __name__=="__main__":
    unittest.main()

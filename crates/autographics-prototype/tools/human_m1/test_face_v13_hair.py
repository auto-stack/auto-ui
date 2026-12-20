"""CPU-only V13 strand and measurement regressions on synthetic skulls."""
import unittest
import numpy as np

from face_v10_hair import TILE
from face_v13_hair import SPEC,Scalp,groom,unit
from face_v13_hair_review import EAR,ear
from mv_measure import read_json


class HairTests(unittest.TestCase):
    def setUp(self):
        self.cfg=read_json(SPEC)
        d=unit(np.random.default_rng(79).normal(size=(920,3)))*[75.,101.,92.]
        self.p={'f1':d+[0.,52.,-87.],'m1':d+[0.,52.,-100.]}

    def test_draped_ear_edge(self):
        for k,p in self.p.items():
            lengths=[]
            for level in ('full','medium'):
                model=groom(p,k,self.cfg[k],level)
                x,f,n,tint,uv=model.finish()
                self.assertTrue({'ear_taper','ear_soft','edge_guard','sideburn'}<=model.counts.keys())
                self.assertEqual(sum(model.counts.values()),len(f))
                self.assertTrue(np.isfinite(x).all() and (tint>0.).all())
                self.assertTrue(((uv*2048.>TILE[:2])&(uv*2048.<TILE[2:])).all())
                np.testing.assert_allclose(np.linalg.norm(n,axis=1),1.)
                np.testing.assert_array_equal(np.unique(f),np.arange(len(x)))
                cross=np.cross(x[f[:,1]]-x[f[:,0]],x[f[:,2]]-x[f[:,0]])
                self.assertGreater(np.linalg.norm(cross,axis=1).min(),2.e-5)
                self.assertTrue(((cross*n[f].sum(axis=1)).sum(axis=1)>=-1.e-9).all())
                lengths.append(len(f))
            self.assertLess(lengths[1],.34*lengths[0])
            for a,b in zip(model.finish(),groom(p,k,self.cfg[k],'medium').finish()):
                np.testing.assert_array_equal(a,b)

    def test_periodic_seam(self):
        for k,p in self.p.items():
            s=Scalp(p,k,self.cfg[k])
            a=np.linspace(-np.pi,np.pi,1801)
            y=s.hairline(a)
            self.assertAlmostEqual(y[0],y[-1],places=9)
            self.assertLess(abs(np.diff(y)).max(),.012)

    def test_ear_distance(self):
        for k,(x,y) in EAR.items():
            blank=np.full((1024,1024,3),150,np.uint8)
            cut=blank.copy()
            cut[:y-30]=70
            cut[y-12:y-6,x]=60
            data=ear(cut,blank,k)
            self.assertEqual(data['gap_px'],[30.,30.,30.])
            self.assertEqual(data['ear_pixels'],0)
            with self.assertRaises(ValueError):
                ear(blank,blank,k)


if __name__=='__main__':
    unittest.main()

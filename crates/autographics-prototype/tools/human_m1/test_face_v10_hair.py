"""Synthetic scalp and animation stream invariants, independent of scan files."""
import json
import unittest

import numpy as np

from face_v10_hair import SPEC,Scalp,Layers,check,normal,comb,parting,fringe,crown,knot,flyaways,accents
from surface import normalize


class HairTests(unittest.TestCase):
    def setUp(self):
        self.c=json.loads(SPEC.read_text(encoding='utf8'))['f1']
        self.head=normalize(np.random.default_rng(90).normal(size=(920,3)))*[75.,101.,92.]+[0.,52.,-87.]

    def test_invalid_settings(self):
        check(self.c)
        for bad in (dict(volume=float('nan')),dict(part=2.),dict(tint=[0.,0.,0.]),dict(seed=False),
                    dict(hairline_mm=10.),dict(bun_mm=-1),dict(unknown=2)):
            with self.assertRaises(ValueError):
                check(dict(self.c,**bad))

    def test_hull_omits_ears_and_nose(self):
        old=Scalp(self.head,'f1',self.c)
        new=Scalp(np.vstack([self.head,[88.,12.,-90.],[0.,41.,29.]]),'f1',self.c)
        d=normal(np.arange(-3.,3.,.05),1.)
        np.testing.assert_allclose(old.radius(d),new.radius(d))
        # The periodic lining is welded at the final column. The support
        # used by nearby free wisps is a sampled, smoothed radial map.
        self.assertAlmostEqual(old.radius(np.array([[0,0,-1]]))[0],
                               old.radius(normal(np.array([-np.pi]),.5*np.pi))[0],delta=.02)

    def mesh(self,level):
        data=Layers(Scalp(self.head,'f1',self.c),level)
        data.lining()
        for fn in (comb,crown,parting,fringe,flyaways,accents,knot):
            fn(data)
        p,f,n,c,uv=data.finish()
        self.assertEqual(len(p),len(np.unique(f)))
        self.assertEqual(len(f),sum(data.counts.values()))
        self.assertTrue(np.isfinite(p).all())
        self.assertTrue(np.isfinite(c).all() and np.min(c)>0.)
        np.testing.assert_allclose(np.linalg.norm(n,axis=1),1.)
        self.assertTrue((uv[:,0]>.01).all() and (uv[:,0]<.091).all())
        self.assertTrue((uv[:,1]>.47).all() and (uv[:,1]<.737).all())
        return p

    def test_repeatability_and_density(self):
        p=self.mesh('medium')
        np.testing.assert_array_equal(p,self.mesh('medium'))
        self.assertLess(len(p),.4*len(self.mesh('full')))

    def test_hairline(self):
        s=Scalp(self.head,'f1',self.c)
        high=Scalp(self.head,'f1',dict(self.c,hairline_mm=3.))
        a=np.linspace(-np.pi,np.pi,512)
        self.assertTrue(np.all(high.hairline(a)<s.hairline(a)))
        self.assertAlmostEqual(s.hairline(a)[0],s.hairline(a)[-1],places=8)


if __name__=='__main__':
    unittest.main()

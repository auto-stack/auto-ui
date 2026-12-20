"""Synthetic heads exercise the V11 guide fields without any downloaded data."""
import json
import unittest

import numpy as np

from face_v11_hair import SPEC,TILE,Scalp,groom,unit


class V11HairTests(unittest.TestCase):
    def setUp(self):
        self.params=json.loads(SPEC.read_text(encoding='utf8'))
        base=unit(np.random.default_rng(90).normal(size=(920,3)))*[75.,101.,92.]
        self.heads={'f1':base+[0.,52.,-87.],'m1':base+[0.,52.,-100.]}

    def test_layers_and_levels(self):
        for actor,p in self.heads.items():
            with self.subTest(actor=actor):
                cfg=self.params[actor]
                tiers=[]
                for level in ('full','medium'):
                    h=groom(p,actor,cfg,level)
                    q,f,n,c,uv=h.finish()
                    self.assertEqual(len(f),sum(h.counts.values()))
                    self.assertEqual(len(q),len(np.unique(f)))
                    self.assertTrue(np.isfinite(q).all())
                    self.assertTrue(np.isfinite(c).all() and c.min()>0.)
                    np.testing.assert_allclose(np.linalg.norm(n,axis=1),1.)
                    self.assertTrue((uv*2048.>TILE[:2]).all() and (uv*2048.<TILE[2:]).all())
                    self.assertEqual('knot' in h.counts,actor=='f1')
                    self.assertTrue({'parting','comb','roots','forelock','flyaway'}<=h.counts.keys())
                    tiers.append(len(f))
                self.assertLess(tiers[1],.32*tiers[0])
                for a,b in zip(h.finish(),groom(p,actor,cfg,'medium').finish()):
                    np.testing.assert_array_equal(a,b)

    def test_boundary_and_height(self):
        a=np.linspace(-np.pi,np.pi,500)
        for k,p in self.heads.items():
            cfg=self.params[k]
            base=Scalp(p,k,cfg).hairline(a)
            high=Scalp(p,k,dict(cfg,hairline_mm=cfg['hairline_mm']+1.)).hairline(a)
            self.assertAlmostEqual(base[0],base[-1],places=8)
            np.testing.assert_allclose(base-high,.011)


if __name__=='__main__':
    unittest.main()

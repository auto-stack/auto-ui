"""Synthetic unit tests for the V15.11 local motion and cross-person model."""
import unittest
import numpy as np

from face_v1511_balance import infer,temporal,PEERS,CFG
from face_v1511_cross import folds
from face_v1511_aim import legacy


class TransferTest(unittest.TestCase):
    @classmethod
    def setUpClass(cls):
        cls.p=np.array([[float(x),float(y),0.] for y in range(6) for x in range(6)])
        cls.f=np.array([[j+x for x in side] for j in range(30) if j%6<5
                        for side in ([0,1,6],[6,1,7])])
        cls.ids=np.arange(0,36,2)
        cls.obs=np.linspace(0,2.,6)[:,None,None]*np.ones((6,18,3))

    def test_held_values_not_required(self):
        # Only the neutral and selected measurements enter infer().
        y=infer(self.p,self.f,self.ids,self.obs,[])
        self.assertLess(np.max(abs(y[:,self.ids]-self.obs)),.001)
        z=infer(self.p,self.f,self.ids,self.obs,[y])
        self.assertLess(np.max(abs(y-z)),.005)
        self.assertEqual(z.shape,(6,36,3))

    def test_no_foreign_static_offset(self):
        z=infer(self.p,self.f,self.ids,self.obs*0.,[np.ones((7,36,3))])
        np.testing.assert_array_equal(z,0.)

    def test_invalid_registration(self):
        for ids in (self.ids[:9],np.zeros(len(self.ids),int),self.ids-1,self.ids+2,self.ids.astype(float)):
            with self.assertRaises(ValueError):infer(self.p,self.f,ids,self.obs,[])
        with self.assertRaises(ValueError):
            infer(self.p,self.f,self.ids,self.obs,[np.zeros((7,35,3))])

    def test_temporal_target(self):
        t=np.array([0.,1.,1.1,3.,4.,5.])
        src=self.obs.copy()
        np.testing.assert_allclose(temporal(src,src,t,.45),src)
        slope=t[:,None,None]+src
        np.testing.assert_allclose(temporal(slope,src,t,.45),slope,atol=1.e-9)
        noisy=src.copy();noisy[1:4:2]+=.7
        q=temporal(noisy,src,t,.45)
        self.assertLess(np.linalg.norm(q-src),np.linalg.norm(noisy-src))

    def test_disjoint_folds(self):
        cases=list(folds())
        self.assertEqual([len(ids) for _,_,ids in cases],[2,2,3])
        for _,_,ids in cases[:2]:
            for key,subject in ids.items():
                self.assertNotEqual(subject,ids[PEERS[key]])
        self.assertNotIn('smile_c',PEERS)

    def test_legacy_axes(self):
        obs={'eyes':[dict(iris=[.4,-.2],width=1.,profile=[0.],top=0.,bottom=0.,gap=1.)]*2,'pose':[0.,0.]}
        np.testing.assert_equal(legacy(obs),[12.,-11.])
        self.assertTrue(all(v<=14. for v in CFG['max_open_mm'].values()))

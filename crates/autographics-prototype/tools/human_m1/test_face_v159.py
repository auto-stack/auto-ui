"""Synthetic controls for the V15.9 space/time solver and transfer clip."""
import unittest
import numpy as np

from face_v159_basis import Basis, check, compress, derivatives, SETUP
from face_v159_sequence import dictionary, errors


class LocalTest(unittest.TestCase):
    @classmethod
    def setUpClass(cls):
        g=np.mgrid[-45.:46.:7.,-50.:51.:7.].reshape(2,-1).T
        cls.p=np.column_stack((g,-.008*np.sum(g*g,axis=1)))
        cls.b=Basis(cls.p,np.ones(len(g),bool))
        cls.times=np.array([0.,.1,.2,.5,.6,.7,.8])
        cls.d=cls.b.design(cls.p)

    def test_weights(self):
        self.assertEqual(self.b.K,128)
        np.testing.assert_allclose(self.b.graph.sum(1),0.,atol=1.e-12)
        self.assertGreaterEqual(np.linalg.eigvalsh(self.b.graph).min(),-1.e-12)
        self.assertTrue(np.all((self.d.sum(1)<=1.) & (self.d.sum(1)>.5)))
        self.assertFalse(self.b.design([[0.,0.,-80.],[80.,0.,0.],[0.,100.,0.]]).any())

    def test_irregular_time(self):
        t=self.times
        d1,d2=derivatives(t)
        np.testing.assert_allclose(d1@t,.1)
        np.testing.assert_allclose(d2@(t*t),.02)
        for ts in ([0,1],[1,2,2],[0,1,np.nan],[1,0,3]):
            with self.assertRaises((ValueError,RuntimeError,AssertionError)):derivatives(ts)
        for bad in (dict(centers=0),dict(temporal=-1.),dict(retained=np.nan)):
            with self.assertRaises((ValueError,RuntimeError,AssertionError)):check(dict(SETUP,**bad))

    def test_fit(self):
        t=self.times
        a=np.broadcast_to(t[:,None,None],(len(t),len(self.p),3)).copy()
        fit=lambda obs,s=True:self.b.fit(self.d,obs,t,temporal=s)
        np.testing.assert_allclose(fit(a),fit(a,False),atol=1.e-8)
        a[2:4]*=-1.
        _,dd=derivatives(t)
        norm=lambda x:np.linalg.norm(dd@x.reshape(len(t),-1))
        self.assertLess(norm(fit(a)),norm(fit(a,False)))
        self.assertLessEqual(np.linalg.norm(fit(a*200.),axis=2).max(),SETUP['limit_mm']+1.e-8)

    def test_compact(self):
        rng=np.random.default_rng(22)
        x=rng.normal(size=(7,3))@rng.normal(size=(3,384))
        x=x.reshape(7,128,3)
        for track in (x,x*0.):
            u,m,stats=compress(track)
            self.assertLessEqual(stats['rank'],3)
            np.testing.assert_allclose((u@m.reshape(len(m),-1)).reshape(x.shape),track,atol=1.e-6)
            np.testing.assert_array_equal(u,compress(track)[0])

    def test_holdout(self):
        x=np.stack([self.p+i for i in self.times])
        prior=dictionary([dict(aligned=x,base=self.p)])
        self.assertEqual(len(prior),1)
        changed=x.copy()
        changed[:,0]=3000.
        mask=np.arange(len(self.p))>0
        r=errors(changed,x,dict(held=mask),self.times)['held']
        self.assertEqual((r['mae'],r['velocity'],r['acceleration']),(0.,0.,0.))

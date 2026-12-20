"""Nasal topology, shape and measurement regression tests on registered control rows."""
import unittest
from copy import deepcopy
import numpy as np

from mv_measure import read_json
from nose_fit import PRIOR, FEATURES, score, proposal, box
from nose_measure import VIEWS
from nose_topology import patch, validate, closed, LIMITS, mirror, CAP, OUT, rings, local_detail
from surface import hm08, refine, split


class TestPatch(unittest.TestCase):
    @classmethod
    def setUpClass(cls):
        p,f,uv,*_=hm08()
        cls.faces=f
        cls.uv=uv
        p=p.astype(float)
        # This deterministic fixture exercises the builder with a non-zero action.
        delta=.001*np.column_stack([p[:,0],p[:,2],p[:,0]])
        cls.data=np.column_stack([p,p+delta,np.ones((len(p),4)),p])
        cls.rec=read_json(PRIOR)["subjects"]

    def test_topology_uv_actions(self):
        original=self.data.copy()
        for control in self.rec.values():
            q,f,uv=patch(self.data,self.faces,self.uv,control)
            self.assertEqual(len(q)-len(original),120)
            self.assertEqual(len(f)-len(self.faces),120)
            self.assertEqual(uv.shape,(*f.shape,2))
            self.assertTrue(np.isfinite(q).all() and np.isfinite(uv).all())
            self.assertTrue(((uv>=0)&(uv<=1)).all())
            self.assertTrue(np.array_equal(self.data,original))
            self.assertTrue(np.array_equal(q[:len(original),9:13],original[:,9:13]))
            np.testing.assert_allclose((q[:,3:6]-q[:,:3])[:len(original)],
                                       original[:,3:6]-original[:,:3],rtol=0,atol=1.e-14)
            self.assertTrue(np.all(q[-120:,9]==1.))
            self.assertTrue(np.array_equal(q[:len(original)][original[:,1]<1.60,:3],
                                           original[original[:,1]<1.60,:3]))
            self.assertTrue((q[CAP,1].mean()-q[OUT,1].mean())>.004)
            np.testing.assert_allclose(q[CAP,:3]*[-1,1,1],q[mirror()[CAP],:3],atol=1.e-8)

    def test_reject_bad_parameters(self):
        p=self.rec["f1"]
        for val in [True, "1", None, float("nan"), float("inf"), 20., -1.]:
            with self.assertRaises(ValueError):
                validate(dict(p,depth=val))
        with self.assertRaises(ValueError):
            validate(dict(p,spacing=8.,half_width=4.9,rim_radius=1.3))
        with self.assertRaises(ValueError):
            validate(dict(p,unknown=1.))
        with self.assertRaises(ValueError):
            validate({})

    def test_control_response(self):
        self.assertEqual(len(LIMITS),24)
        control=self.rec["f1"]
        base=patch(self.data,self.faces,self.uv,control)[0]
        for k,(lo,hi) in LIMITS.items():
            with self.subTest(axis=k):
                d=.04*(hi-lo)*(1. if control[k]<(hi+lo)*.5 else -1.)
                trial=patch(self.data,self.faces,self.uv,dict(control,**{k:control[k]+d}))[0]
                self.assertGreater(np.max(abs(trial[:,:3]-base[:,:3])),1.e-7)
        deep=rings(dict(control,depth=8.),1.)
        shallow=rings(dict(control,depth=5.),1.)
        np.testing.assert_array_equal(deep[0],shallow[0])
        self.assertGreater(deep[-1][:,1].mean(),shallow[-1][:,1].mean())

    def test_bad_winding(self):
        invalid=self.faces.copy()
        invalid[0]=invalid[0,::-1]
        with self.assertRaises(ValueError):
            closed(invalid,len(self.data))
        with self.assertRaises(ValueError):
            closed(self.faces[:-1],len(self.data))

    def test_uv_copies_remain_coincident(self):
        p,f,uv=patch(self.data,self.faces,self.uv,self.rec["f1"])
        a,q,uv=refine(p,f,uv)
        n=np.tile([0.,0.,1.],(len(a),1))
        buf=np.column_stack([a[:,:3],n,a[:,3:6],n,a[:,6:10],np.zeros(len(a)),a[:,10:]])
        buf,tex,tri=split(buf,q,uv)
        rows=np.column_stack([buf[:,:16],tex,buf[:,16:]])
        _,inv,cnt=np.unique(rows[:,:3],axis=0,return_inverse=True,return_counts=True)
        duplicates=np.flatnonzero(cnt[inv.ravel()]>1)
        self.assertGreater(len(duplicates),0)
        detail,new_faces=local_detail(rows,tri)
        np.testing.assert_array_equal(detail[duplicates], rows[duplicates,:22])
        self.assertGreater(len(new_faces),len(tri))

    def test_scoring_missing(self):
        self.assertEqual([box(v)[:2] for v in VIEWS],[[0,0],[512,0],[1024,0],[0,512],[512,512],[1024,512]])
        a={v:dict(ok=True,features=dict.fromkeys(fields,.25)) for v,fields in FEATURES.items()}
        self.assertEqual(score(a,a),0.)
        self.assertEqual(self.rec["m1"],proposal(self.rec["m1"],a,a,1.))
        b=deepcopy(a)
        b["front"]["ok"]=False
        self.assertIsNone(score(a,b))


if __name__=="__main__":
    unittest.main()

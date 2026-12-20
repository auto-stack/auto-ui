"""Independent surface-scoring tests on synthetic grids. No unseen inputs."""
from types import SimpleNamespace
import unittest

import numpy as np

from nose_anatomy import LIMITS
from nose_v5_holdout import (apply_fit, evaluate, exact_distance, independent,
                             observed, summarize, wing)
from surface import normals


def fixture():
    y,x=np.mgrid[-13:21:1.5,-22:23:1.5]
    z=-.022*x*x-.012*y*y
    p=np.column_stack([x.ravel(),y.ravel(),z.ravel()])
    i=np.arange(len(p)).reshape(x.shape)[:-1,:-1].ravel()
    stride=x.shape[1]
    f=np.vstack([np.c_[i,i+1,i+stride],np.c_[i+1,i+1+stride,i+stride]])
    normal=normals(p,f)
    axes={k:np.zeros_like(p) for k in LIMITS}
    field=lambda x,y:normal*np.exp(-.5*((p[:,0]-x)**2+(p[:,1]-y)**2)/5.**2)[:,None]
    axes["ridge"]=field(0.,8.)
    chart=SimpleNamespace(p=p,tri=f,axes=axes,n0=[normal],morph=[],
                          interior=np.zeros(len(p)),locked=np.ones(len(p)))
    chart.offset=lambda params:sum(v*axes[k] for k,v in params.items())
    high=np.stack([field(-13.,-4.),field(13.,-4.)],axis=-1)
    return chart,high


class IndependentChecks(unittest.TestCase):
    def test_exact_distance_to_large_face_vs_close_centroids(self):
        # A centroid shortlist would prefer the small off-plane triangle.
        p=np.array([[-90.,-30.,0.],[90.,-30.,0.],[0.,120.,0.],
                    [-.5,-.5,1.],[.5,-.5,1.],[0.,.5,1.]])
        f=np.array([[0,1,2],[3,4,5]])
        d=exact_distance(p,f,np.array([[0.,0.,.01],[0.,-31.,0.],[0.,0.,1.]]))
        np.testing.assert_allclose(d,[.01,1.,0.],atol=1.e-10)

    def test_identity_guard(self):
        chart,_=fixture()
        samples={k:(chart.p*i,chart.tri,dict(id=k)) for i,k in enumerate(("Test-A","Test-B"),1)}
        independent(["Train"],samples)
        with self.assertRaisesRegex(ValueError,"training"):
            independent(["test-b"],samples)
        first,second=samples.values()
        with self.assertRaisesRegex(ValueError,"Duplicated"):
            independent([],{"Test-A":first,"Test-B":(*first[:2],second[2])})
        with self.assertRaisesRegex(ValueError,"training"):
            independent([],{"Test-A":first,"HSR0028-Body-999":(*second[:2],dict(id="HSR0028"))})

    def test_fit_does_not_use_hidden_vertices(self):
        chart,high=fixture()
        p=chart.p+.35*chart.axes["ridge"]
        hidden=wing(p,"neg")
        changed=p.copy()
        changed[hidden,2]-=1.7
        for a,b in zip(observed(p,chart.tri,"neg"),observed(changed,chart.tri,"neg")):
            np.testing.assert_array_equal(a,b)
        def case(q):
            return evaluate(chart,high,(q,chart.tri,{}),folds=("neg",))["folds"]["neg"]
        a,b=case(p),case(changed)
        self.assertTrue(set(a["score_ids"]).isdisjoint(a["train_ids"]))
        for k in ("shift_mm","rotation_rad","train_ids"):
            self.assertEqual(a[k],b[k])
        for k in ("low","high"):
            self.assertEqual(a[k]["parameters"],b[k]["parameters"])
            self.assertEqual(a[k]["delta_sha256"],b[k]["delta_sha256"])
            self.assertNotEqual(a[k]["metrics"]["area_rms_mm"],b[k]["metrics"]["area_rms_mm"])

    def test_direct_fit_and_blind_regions(self):
        chart,high=fixture()
        p=chart.p+high@np.array([.9,.75])
        result=evaluate(chart,high,(p,chart.tri,dict(id="mock")))
        f=result["folds"]
        for k in ("neg","pos","both"):
            self.assertTrue(set(f[k]["score_ids"]).isdisjoint(f[k]["train_ids"]))
        self.assertEqual(set(f["neg"]["score_ids"])|set(f["pos"]["score_ids"]),
                         set(f["both"]["score_ids"]))
        direct=f["all"]
        self.assertLess(direct["high"]["metrics"]["area_rms_mm"],
                        direct["low"]["metrics"]["area_rms_mm"])
        self.assertTrue(np.isfinite(apply_fit(chart,high,direct["high"])).all())
        self.assertEqual(summarize({"a":{"mock":result}})["all"]["improved_pairs"],1)
        wrong=dict(direct["high"]["parameters"],residual=[7.,0.])
        with self.assertRaises(ValueError):
            apply_fit(chart,high,dict(parameters=wrong))


if __name__=="__main__":
    unittest.main()

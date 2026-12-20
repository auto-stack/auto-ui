"""V7 acceptance, cached payload, displacement and contact invariants."""
import unittest
from types import SimpleNamespace
from unittest.mock import patch

import numpy as np

from face_v6_views import KEYS
from face_v7_bake import unpack
from face_v7_fit import compare_regions,trial_controls,refinements
from face_v7_model import check,defaults,PRIOR
from face_v7_oral import contact_report
from face_v7_surface import smooth_patch
from mv_measure import read_json


class Face7Test(unittest.TestCase):
    def test_every_candidate_bounded(self):
        count=0
        for k in KEYS:
            for group,choices in [("p",trial_controls(k)),*refinements(k)]:
                for c in choices:
                    check(c)
                    count+=1
            for bad in (dict(skin=False),dict(drop=float("nan")),dict(lip=-3.),dict(unknown=1.)):
                with self.assertRaises(ValueError):
                    check({**defaults(k),**bad})
        self.assertEqual(count,73)

    def test_regression_is_not_compensated(self):
        gates=read_json(PRIOR)["gates"]
        base=dict(nose_mean=1.,ratio_mean=1.,philtrum=2.,upper_lip=3.,midface=2.,lip_line=9.)
        v=dict(base,midface=.2,upper_lip=.4,philtrum=3.)
        self.assertEqual(set(compare_regions(base,v,[.20,-.2,-.1],gates)["excess"]),{"nose_single","philtrum"})
        with self.assertRaises(ValueError):
            compare_regions(base,dict(v,lip_line=float("nan")),[0,0,0],gates)
        with self.assertRaises(ValueError):
            compare_regions(base,v,[0,0],gates)

    def test_lossless_sparse_layer(self):
        ids=np.array([1,3],dtype=np.uint32)
        values=np.arange(18).reshape(2,9)/100.
        v=np.column_stack(unpack(ids,values,5))
        np.testing.assert_array_equal(v[ids],values)
        self.assertFalse(v[[0,2,4]].any())
        for invalid in ([1,1],[3,1],[0,5],[-1,2]):
            with self.assertRaises(ValueError):
                unpack(np.array(invalid),values,5)
        with self.assertRaises(ValueError):
            unpack(ids,values[:,:8],5)

    def test_no_cross_sheet_bleeding(self):
        p=np.array([[0.,0,0],[1.,0,0],[18.,0,0],[19.,0,0]])
        q=smooth_patch(p,np.array([2.,100.,-1.,-1.]),np.array([1.,0.,1.,1.]),1.)
        np.testing.assert_allclose(q,[2.,2.,-1.,-1.])

    def test_contact_labels(self):
        # Two skin, two tooth and two tongue triangles.
        f=np.arange(18).reshape(-1,3)
        m=SimpleNamespace(f=f,head=np.arange(18)<6,a=np.zeros(18),y=np.full(18,-30.),
                          z=np.zeros(18),teeth=(np.arange(18)>=6)&(np.arange(18)<12))
        v=np.zeros((18,3))
        hits=np.array([[1,0],[1,2],[4,1],[2,3],[3,5],[4,5]])
        with patch("face_v7_oral._crosses",return_value=hits):
            result,=contact_report(m,np.arange(18)>=12,v,v,v,[(0.,0.)])
        self.assertEqual(result["total"],6)
        self.assertEqual(list(result["counts"].values()),[1]*6)


if __name__=="__main__":
    unittest.main()

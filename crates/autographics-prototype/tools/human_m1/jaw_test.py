"""Numerical regression for the four M1 synthetic adult controls. No rendering."""
from pathlib import Path
import unittest

import numpy as np

from fusion import neck_diagnostics
from transfer import _raw_field, constrained_jaw, field

HEAD = Path(__file__).resolve().parents[4]/"artifacts/age-human-m1/head"


def lip_mm(v):
    return 1000*np.linalg.norm(v[520]-v[523])


def edge_p99(v, q, faces, weights):
    a,b = faces.ravel(), np.roll(faces,-1,axis=1).ravel()
    keep = (a<b) & (weights[a]>.95) & (weights[b]>.95)
    a,b = a[keep],b[keep]
    rest = np.linalg.norm(v[a]-v[b],axis=1)
    moved = np.linalg.norm(q[a]-q[b],axis=1)
    return np.percentile(np.abs(moved/rest-1),99)


class JawControls(unittest.TestCase):
    @classmethod
    def setUpClass(cls):
        with np.load(HEAD/"open-probes.npz",allow_pickle=False) as f:
            cls.probes = dict(f)
        cls.heads = {}
        for case in ("f1","m1","f2","m2"):
            with np.load(HEAD/(case+".npz"),allow_pickle=False) as f:
                cls.heads[case] = dict(f)

    def test_opening_and_seams(self):
        for name,h in self.heads.items():
            with self.subTest(case=name):
                v,w,f = h["v"],h["neck_blend"],h["faces"]
                old,emotion,gaze,_ = field(dict(h,legacy_jaw=True),self.probes)
                np.testing.assert_array_equal(old,_raw_field(h,self.probes)[0])
                new,expression,eyes,_ = field(h,self.probes)
                np.testing.assert_array_equal(emotion,expression)
                np.testing.assert_array_equal(gaze,eyes)
                np.testing.assert_array_equal(v[w==0],new[w==0])
                upper = v[:,1]>=v[5072,1]
                np.testing.assert_array_equal(v[upper],new[upper])
                for i in (5225,780):
                    self.assertTrue(0.<v[i,2]-new[i,2]<.004)
                    self.assertLess(v[i,2]-new[i,2],.5*(v[i,2]-old[i,2]))
                self.assertGreater(lip_mm(new)-lip_mm(v),11.)
                self.assertAlmostEqual(lip_mm(new),lip_mm(old),delta=1.3)
                self.assertAlmostEqual(new[520,1]-new[523,1],old[520,1]-old[523,1])
                before = neck_diagnostics(f,v,old,w)["length_error_max"]
                after = neck_diagnostics(f,v,new,w)["length_error_max"]
                self.assertLess(after,min(before,.05))
                self.assertLess(edge_p99(v,new,f,w),edge_p99(v,old,f,w))
                print(f"{name}: chin Z {(old[5225,2]-v[5225,2])*1000:.2f} → "
                      f"{(new[5225,2]-v[5225,2])*1000:.2f} mm; "
                      f"lip {lip_mm(v):.2f} / {lip_mm(old):.2f} / {lip_mm(new):.2f} mm; "
                      f"neck edge max {before:.2%} → {after:.2%}")

    def test_identity_and_translated_same_topology(self):
        h = self.heads["f1"]
        v = h["v"]
        np.testing.assert_array_equal(constrained_jaw(h,v),v)
        raw = _raw_field(h,self.probes)[0]
        expected = constrained_jaw(h,raw)
        translation = np.array([.002,-.004,.009])
        changed = dict(h,v=v+translation)
        result = constrained_jaw(changed,raw+translation)
        np.testing.assert_allclose(result,expected+translation,atol=1.e-12,rtol=0.)

    def test_reject_invalid_targets(self):
        h = self.heads["f1"]
        v = h["v"]
        raw = _raw_field(h,self.probes)[0]
        with self.assertRaisesRegex(ValueError,"Reversed"):
            constrained_jaw(h,2*v-raw)
        malformed = raw.copy()
        malformed[780,2] = np.nan
        with self.assertRaisesRegex(ValueError,"landmarks"):
            constrained_jaw(h,malformed)
        bad = v.copy()
        bad[791,2] = bad[780,2]
        with self.assertRaisesRegex(ValueError,"landmarks"):
            constrained_jaw(dict(h,v=bad),raw)
        bad = v.copy()
        bad[435] = bad[7195]
        with self.assertRaisesRegex(ValueError,"corners"):
            constrained_jaw(dict(h,v=bad),raw)


if __name__=="__main__":
    unittest.main()

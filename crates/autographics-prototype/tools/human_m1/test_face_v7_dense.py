"""V7 correspondence and protected-contact invariants."""
from pathlib import Path
from types import SimpleNamespace
import unittest

import numpy as np
from scipy.sparse import eye

from face_v7_dense import bounded,kernel,relay,protect,Transfer,load_field
from face_v6_model import Midface
from face_v6_views import pair,KEYS
from mv_measure import read_json
from nose_topology import LIP,WALL,INNER,CAP,mirror

DATA=Path(__file__).resolve().parents[4]/"artifacts"/"age-human-m1"
LAB=DATA/"face-v6-lab"
ROOT=DATA/"face-v6-review"


class DenseTest(unittest.TestCase):
    def test_support_and_mass(self):
        src=np.array([[0.,0.,0.],[0.,0.,0.]])
        dst=np.array([[0.,0.,0.],[80.,0.,0.]])
        w,fade=kernel(src,dst,np.array([1,1]),np.array([2.,6.]))
        np.testing.assert_allclose(w.toarray(),[[.25,.75],[0,0]])
        self.assertGreater(fade[0],0.)
        self.assertEqual(fade[1],0.)

    def test_limiter_preserves_direction(self):
        v=np.array([[0.,0.,0.],[9.,12.,0.]])
        out=bounded(v,np.array([.4,.5]))
        np.testing.assert_array_equal(out[0],np.zeros(3))
        self.assertTrue(.45<np.linalg.norm(out[1])<.5)
        np.testing.assert_allclose(out[1,0]/out[1,1],.75)

    def test_relay_has_no_reordering(self):
        t=SimpleNamespace(backward=eye(4,format="csr"),rows=np.arange(4),
                          forward=eye(4,format="csr"),reg=np.arange(4))
        values=np.arange(36.).reshape(3,4,3)
        np.testing.assert_array_equal(relay(t,values),values)
        t.forward[2,2]=0.
        with self.assertRaises(ValueError):
            relay(t,values)

    def test_naris_seam_and_lower_lip_locked(self):
        m=SimpleNamespace(a=np.array([8.,0.,0.,20.,24.,35.]),y=np.array([-9.,-17.,-34.,-37.,-48.,-15.]),
                          z=np.array([5.,1.,2.,-2.,-2.,-11.]),active=np.ones(6),
                          root=np.array([16.,-13.,-2.]),sn=-17.,seam=-36.)
        np.testing.assert_array_equal(protect(m),[0.,0.,0.,0.,0.,1.])

    @unittest.skipUnless((ROOT/"report.json").is_file() and (LAB/"field.npz").is_file(),
                         "V6 paired experiment not installed")
    def test_recipients_and_training_dependence(self):
        data,_=load_field(LAB)
        for key in KEYS:
            with self.subTest(key=key):
                actor,folder=pair(ROOT,key,True)
                recipe=read_json(ROOT/("controls" if actor==key else "studies")/(key+".at"))
                m=Midface(folder/(key+".glb"),actor,recipe["driver"])
                transfer=Transfer(m,data)
                a,b,info=transfer.apply()
                self.assertEqual(info["regions"]["all"]["supported"],805)
                self.assertGreater(info["rows"],100)
                ids=np.concatenate([LIP,WALL,INNER,CAP])
                inner=m.ids[np.r_[ids,mirror()[ids]]]
                for d in (a,b):
                    self.assertFalse(d[~m.head].any())
                    self.assertFalse(d[inner].any())
                    self.assertFalse(d[m.y<m.seam+2.75].any())
                    np.testing.assert_array_equal(d,d[m.unique][m.weld])
                # Disable only the trained conditional terms. The recipient's
                # registered anatomy, controls and mean shape remain identical.
                transfer.field={k:np.zeros_like(v) if k.endswith("_coef") else v
                                for k,v in data.items()}
                baseline,expr,_=transfer.apply()
                self.assertGreater(float(np.linalg.norm(a-baseline)),1.e-3)
                self.assertGreater(float(np.linalg.norm(b-expr)),1.e-3)


if __name__=="__main__":
    unittest.main()

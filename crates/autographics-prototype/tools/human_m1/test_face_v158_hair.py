"""Standalone tests of V15.8 hair configuration and atlas invariants."""
import unittest
import numpy as np
from face_v158_hair import SPEC, check, retune
from mv_measure import read_json


class HairControls(unittest.TestCase):
    def test_safety(self):
        sample=read_json(SPEC)
        for k in ('f1','m1'):
            check(sample[k])
            for values in (dict(root_blend=1.01),dict(bend_mm=-.1),dict(down_mm=np.nan),
                           dict(occlusion=0.),dict(pigment=np.inf),dict(tuft_mm=False),dict(camera=True)):
                with self.assertRaises(ValueError):
                    check(dict(sample[k],**values))
            with self.assertRaises(ValueError):
                check({n:v for n,v in sample[k].items() if n!='root_blend'})

    def test_keep_fibre_channels(self):
        core=np.full((512,144,3),72,dtype='uint8')
        core[:30,:26]=209
        opt=np.empty((256,72,4),dtype='uint8')
        opt[:]=[74,215,255,0]
        opt[:15,:13]=[143,236,0,0]
        for k in ('f1','m1'):
            cfg=read_json(SPEC)[k]
            a,b=core.copy(),opt.copy()
            c,d=core.copy(),opt.copy()
            retune(a,b,cfg)
            retune(c,d,cfg)
            np.testing.assert_array_equal(a,c)
            np.testing.assert_array_equal(b,d)
            np.testing.assert_array_equal(b[:,:,2:],opt[:,:,2:])
            self.assertTrue(a[-1,-1,0]<core[-1,-1,0])
            self.assertTrue(b[-1,-1,0]<opt[-1,-1,0])
            with self.assertRaises(ValueError):
                retune(a,b,cfg)

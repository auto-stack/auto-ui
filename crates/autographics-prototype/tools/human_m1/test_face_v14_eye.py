"""Synthetic checks. No GPU or downloaded subjects are needed."""
import unittest
import numpy as np
from face_v14_eye import check,CONFIG,read_json
from face_v14_eye_motion import keys,START,END,COUNT,FPS
from face_v11 import TARGETS
from face_v13_eye import GAZE


class EyeTest(unittest.TestCase):
    def setUp(self):
        self.t=np.arange(6.,10.,1./90.)
        self.points=np.column_stack((self.t,512.+120*np.sin(5*self.t),384.+120*np.cos(6*self.t)))

    def test_controls(self):
        for k in ('f1','m1'):
            c=read_json(CONFIG)[k]
            check(c)
            for invalid in (dict(c,closure=1.),dict(c,root_mm=-.01),dict(c,tint=float('nan'))):
                with self.assertRaises(ValueError):
                    check(invalid)

    def test_channel_mapping(self):
        times,w,info=keys(self.points)
        self.assertEqual(len(times),COUNT+1)
        self.assertFalse(w[[0,-1]].any())
        np.testing.assert_allclose(times[:,0],np.arange(COUNT+1)/FPS)
        xy=np.array(info['xy'])
        a=(xy-[512.,384.])*[.012,-.012]+[3.2,0.]
        np.testing.assert_allclose(w[START:END]@np.array([GAZE[k] for k in TARGETS]),a,atol=1.e-6)

    def test_blink_is_separate(self):
        _,w,info=keys(self.points)
        blink=w[:,TARGETS.index('blink')]
        self.assertFalse(blink[:END].any())
        self.assertEqual(blink.max(),1.)
        self.assertTrue(np.all((w[blink>0]>0).sum(1)==1))
        self.assertEqual(len(info['xy']),96)

    def test_invalid_input(self):
        z=self.points.copy()
        z[:,1]=3500.
        for p in (self.points[::-1],self.points[::10],self.points[:100],z):
            with self.assertRaises(ValueError):
                keys(p)

    def test_interpolation(self):
        _,w,z=keys(self.points)
        self.assertEqual(z['t'][0],6.25)
        self.assertLess(z['t'][-1],9.25)
        self.assertLess(z['max_bracket_ms'],12.)
        self.assertLessEqual(np.max(w.sum(1)),1.)


if __name__=='__main__':
    unittest.main()

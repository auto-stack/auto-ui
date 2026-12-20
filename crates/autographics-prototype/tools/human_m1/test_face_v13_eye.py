"""Small analytical fixtures for V13 closure and motion. No actor inputs required."""
import unittest
import numpy as np
from face_v8_eyes import UPPER,LOWER
from face_v13_eye import CONFIG,GAZE,TARGETS,aim,check,fit,adjust,orbit
from face_v13_eye_motion import SCRIPT,COUNT,FPS,keys
from mv_measure import read_json


class EyeTests(unittest.TestCase):
    def test_controls(self):
        for actor in ('f1','m1'):
            cfg=read_json(CONFIG)[actor]
            check(cfg)
            for v in (True,float('nan'),float('inf'),-.03,1.12):
                with self.assertRaises(ValueError):
                    check(dict(cfg,compression=v))

    def test_alignment(self):
        cfg=read_json(CONFIG)['f1']
        self.assertEqual(set(GAZE),{'rest',*TARGETS})
        for name in GAZE:
            target=aim(cfg,np.zeros(3),name)
            for side in (-1,1):
                center=np.array([side*31.,0.,0.])
                gaze=orbit(center,target).apply([0.,0.,1.])
                np.testing.assert_allclose(center+gaze*(target[2]/gaze[2]),target,atol=1e-8)

    def test_depth_on_opposed_walls(self):
        cfg=read_json(CONFIG)['m1']
        for side in (-1,1):
            upper,lower=UPPER[side],LOWER[side]
            ids=np.r_[upper,lower]
            opened=np.zeros((ids.max()+1,3))
            for s,d in ((1.,upper),(-1.,lower)):
                opened[d,0]=np.linspace(-12.,12.,len(d))
                opened[d,1:]=[3.2*s,15.+s*.8]
            shut=opened.copy()
            shut[upper,1]=.03
            shut[lower,1]=-.03
            solution=fit(opened,shut,ids,side,cfg)
            q=shut.copy()
            adjust(q,ids,side,cfg,'blink',solution)
            np.testing.assert_array_equal(q[:,:2],shut[:,:2])
            near=ids[abs(q[ids,0])<7.]
            self.assertAlmostEqual(np.ptp(q[near,2]),1.6*(1.-cfg['compression']))

    def test_motion_loop(self):
        t,v=keys(read_json(SCRIPT)['waypoints'])
        self.assertEqual(t.shape,(COUNT+1,1))
        self.assertAlmostEqual(float(t[-1,0]),COUNT/FPS)
        np.testing.assert_array_equal(v[0],v[-1])
        self.assertEqual(set(np.flatnonzero(v.any(0))),{TARGETS.index(n) for n in
                         ('gaze','look_up','look_down','blink')})
        self.assertTrue((v>=0).all() and (v.sum(1)<=1.).all())
        self.assertEqual(int((v[:,TARGETS.index('blink')]==1.).sum()),4)

    def test_invalid_motion(self):
        rest=[0.,0.,0.,0.]
        for row in ([0,*rest],[6,0,0,0,-.2],[2.5,*rest],[3,0,.6,0,.2]):
            with self.assertRaises(ValueError):
                keys([[0,*rest],row,[COUNT,*rest]])


if __name__=='__main__':
    unittest.main()

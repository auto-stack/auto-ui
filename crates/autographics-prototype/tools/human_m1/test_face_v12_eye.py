"""Geometry-only tests. No detector, external actor or GPU is required."""
import unittest
import numpy as np

from face_v8_eyes import UPPER,LOWER,curve
from face_v11 import TARGETS
from face_v12_eye import CONFIG,CHART,FLAT,GAZE,aim,orbit,check,lid,fringe
from face_v12_eye_review import CENTERS,reflection
from mv_measure import read_json


class EyeTests(unittest.TestCase):
    def test_controls(self):
        self.assertEqual(set(GAZE),{'rest',*TARGETS})
        self.assertGreater(np.max(abs(CHART-FLAT)),.062)
        for k in CENTERS:
            cfg=read_json(CONFIG)[k]
            check(cfg)
            for bad in [None,True,'1300',float('nan'),-100,99999]:
                with self.assertRaises(ValueError):
                    check(dict(cfg,focus_mm=bad))
            with self.assertRaises(ValueError):
                check(dict(cfg,unknown=1))
            del cfg['fold_mm']
            with self.assertRaises(ValueError):
                check(cfg)

    def test_joint_target(self):
        middle=np.array([.02,36.5,-23.2])
        for k in CENTERS:
            cfg=read_json(CONFIG)[k]
            for name in GAZE:
                target=aim(cfg,middle,name)
                self.assertAlmostEqual(target[2]-middle[2],cfg['focus_mm'])
                for side in (-1,1):
                    center=middle+[30.8*side,0.,-.1*side]
                    rotation=orbit(center,target)
                    ray=rotation.apply([0.,0.,1.])
                    self.assertAlmostEqual(np.linalg.det(rotation.as_matrix()),1.)
                    np.testing.assert_allclose(center+ray*((target[2]-center[2])/ray[2]),target,atol=1.e-8)

    def test_lash_motion_and_gap(self):
        for k in CENTERS:
            cfg=read_json(CONFIG)[k]
            for side in (-1,1):
                upper,lower=UPPER[side],LOWER[side]
                for name,gap in [('rest',8.),('blink',.1)]:
                    q=np.zeros((max(upper+lower)+1,3))
                    for ids,y,z in [(upper,gap*.5,15.9),(lower,-gap*.5,14.3)]:
                        q[ids,0]=np.linspace(-11.6,11.6,len(ids))
                        q[ids,1:]=[y,z]
                    ids=[0,*upper,*lower]
                    q[ids]+=lid(q,ids,side,cfg,name)
                    np.testing.assert_array_equal(q[0],np.zeros(3))
                    x=np.linspace(-7.,7.,57)
                    delta=curve(q,upper,x)-curve(q,lower,x)
                    self.assertGreater(delta[:,1].min(),gap*.80)
                    self.assertLess(delta[:,1].max(),gap*1.20)
                    self.assertLess(abs(delta[:,2]).max(),1.6)
                    fringe(q,np.arange(2042),side,cfg,name=='blink')
                    strands=q[:1872].reshape(-1,6,2,3)
                    path=strands.mean(2)
                    self.assertTrue((np.diff(path[:,:,2],axis=1)>0.).all())
                    self.assertTrue((np.diff(path[:106,0,0])>0.).all())
                    self.assertTrue((np.diff(path[106:,0,0])>0.).all())
                    rise=path[:106,-1,1]-path[:106,0,1]
                    self.assertTrue((rise>0. if name=='rest' else rise<0.).all())
                    self.assertTrue((np.linalg.norm(strands[:,:,1]-strands[:,:,0],axis=2)>0.).all())

    def test_fixed_window(self):
        frame=np.zeros((1024,1024,3),dtype=np.uint8)
        for k,(x,y) in CENTERS.items():
            frame.fill(0)
            frame[y,x+186]=255
            self.assertIsNone(reflection(frame,k)['peak_delta_px'])
            frame[y-91,x-11]=205
            result=reflection(frame,k)
            self.assertEqual(result['over180'],1)
            self.assertEqual(result['peak_delta_px'],[-11,-91])


if __name__=='__main__':
    unittest.main()

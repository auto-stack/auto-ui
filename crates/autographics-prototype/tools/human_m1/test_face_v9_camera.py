"""Numerical checks for independent camera observations."""
import unittest
import numpy as np

from face_v9_camera import FOCAL, SIDE, GROUPS, STAGES, landmark_error, summarize, viewport
from nose_calibrated import Camera


class CameraTest(unittest.TestCase):
    def setUp(self):
        self.cam=Camera(np.array([0.,0.,-2000.]),np.eye(3),13000.,np.array([1810.,2900.]),
                        np.array([.15,-.04,.01]),(3712,5568))

    def test_project_off_axis(self):
        names=[k for group in GROUPS.values() for k in group]
        self.assertEqual(len(set(names)),14)
        rays=np.column_stack((np.linspace(-.07,.06,14),np.linspace(.05,.02,14),np.ones(14)))
        photo=self.cam.project(self.cam.C+12*rays)
        screen=SIDE*.5+FOCAL*rays[:,:2]
        def compare(delta):
            return landmark_error(dict(ok=True,width_px=900,points=dict(zip(names,photo+delta))),
                                  dict(ok=True,points=dict(zip(names,screen))),self.cam)
        self.assertLess(compare(0)['mean_pp'],1.e-10)
        shifted=compare([3.,4.])
        self.assertAlmostEqual(shifted['summary_px']['mean'],5.)
        self.assertAlmostEqual(shifted['mean_pp'],100.*5/900)
        self.assertAlmostEqual(shifted['regions_px']['chin'],5.)

    def test_undetected_case_excluded_for_all(self):
        def row(p):
            return dict(photo=dict(width_px=100.),stages={
                k:dict(error=dict(ok=k!='scan' or p>0,mean_pp=p,regions_px=dict.fromkeys(GROUPS,p)))
                for k in STAGES})
        stats=summarize([row(1.),row(2.),row(0.)])
        self.assertEqual(stats['qualified'],3)
        self.assertEqual(stats['paired'],2)
        for stage in stats['stages'].values():
            self.assertEqual(stage['mean_pp'],1.5)
            self.assertEqual(stage['regions_pp']['mouth'],1.5)
        self.assertEqual(summarize([row(0.)])['stages'],{})

    def test_viewport_preserves_focal_length(self):
        info=dict(seed_mm=[0,0,0],origin_mm=[0,0,0],translation_mm=[0,0,0],frame=np.eye(3))
        _,origin,window,start,end=viewport(self.cam,info)
        self.assertTrue(np.all(origin>=0))
        self.assertTrue(np.all(origin+window<=self.cam.size))
        np.testing.assert_allclose((end-start)/window,FOCAL/self.cam.f)
        np.testing.assert_allclose((start-SIDE*.5)/FOCAL,(origin-self.cam.pp)/self.cam.f)

"""Synthetic checks for the full-face calibration protocol. No private fixtures."""
import unittest

import numpy as np
from scipy.spatial.transform import Rotation

from face_v8_calibration import BOXES, aggregate, compare, correlation, raster, regions, to_face, to_world
from nose_calibrated import Camera


class Calibration(unittest.TestCase):
    def test_world_roundtrip_after_head_rotation(self):
        info = dict(frame=Rotation.from_rotvec([.8,-.2,.1]).as_matrix(),
                    seed_mm=[35.,188.,1550.], origin_mm=[.3,.1,-.5], translation_mm=[-.2,.1,.8])
        grid = np.arange(42.,dtype=float).reshape(2,7,3)
        np.testing.assert_allclose(to_face(to_world(grid,info),info),grid,atol=1.e-10)

    def test_front_surface_two_windings_holes_and_zero_area(self):
        p = np.array([[-1,-1,0.],[1,-1,2.],[-1,1,4.]])
        points = np.vstack([p,p+[0.,0.,1.]])
        result = raster(points,np.array([[0,1,2],[3,5,4],[0,0,1]]),extent=2)
        np.testing.assert_allclose(result[2,2],[0.,0.,4.])
        self.assertEqual(np.isfinite(result[:,:,2]).sum(),6)
        self.assertTrue(np.isnan(result[3,3,2]))

    def test_patch_no_search_mask_and_contrast(self):
        image = np.random.default_rng(123).normal(110.,30.,(13,13))
        mask = np.ones((13,13),bool)
        mask[0,0] = False
        stats = correlation(image,1.8*image+10.,mask)
        self.assertEqual(stats['n'],8)
        self.assertAlmostEqual(stats['mean'],1.)
        self.assertAlmostEqual(correlation(image,-image,mask)['median'],-1.)
        self.assertEqual(correlation(image,image*0.,mask)['median'],0.)
        self.assertEqual(correlation(image,image,mask&False),dict(n=0))

    def test_paired_unchanged_and_deeper_model(self):
        y,x = np.mgrid[-70:71,-70:71]
        g = np.dstack([x,y,x*0.]).astype(float)
        rois = regions(g)
        self.assertTrue((sum(rois.values())<=1).all())
        self.assertTrue((abs(x[sum(rois.values())>0])<51).all())
        camera = Camera(np.array([0.,0.,-1000.]),np.eye(3),1000.,np.array([500.,500.]),np.zeros(3),(1000,1000))
        info = dict(seed_mm=[0.,0.,0.],frame=np.eye(3),translation_mm=[0.,0.,0.],origin_mm=[0.,0.,0.])
        rig = dict(source_pose='HSR0028-Body-058',test_cameras=['A02','A03'],scan=info)
        view = (camera,lambda q:q[...,0]*2+q[...,1],np.ones(x.shape,bool),{})
        views = dict.fromkeys(('A05','A02','A03'),view)
        changed = g+[0.,0.,2.]
        changed[70,70,2] = np.nan
        report = compare(dict(scan=g,v7=g,v8=changed),rig,views)
        test = dict(A02=dict(camera_status='ok'),A03=dict(camera_status='inconsistent'))
        stats = aggregate({'synthetic':dict(test=test,models={'demo':report})})
        self.assertEqual(report['regions']['nose']['missing']['v8'],1)
        for k in BOXES:
            self.assertEqual(stats[k]['mae_mm'],dict(v7=0.,v8=2.))
            self.assertEqual(stats[k]['qualified']['pairs'],1)
            self.assertEqual(stats[k]['all']['pairs'],2)
            self.assertEqual(stats[k]['qualified']['projected_gap_px']['v7'],0.)
            self.assertGreater(stats[k]['qualified']['projected_gap_px']['v8'],0.)
        changed[rois['eye'],2] = np.nan
        with self.assertRaisesRegex(ValueError,'Incomplete common support'):
            compare(dict(scan=g,v7=g,v8=changed),rig,views)


if __name__ == '__main__':
    unittest.main()

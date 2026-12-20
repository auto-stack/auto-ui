"""Calibration rotation and equal camera weighting for full V10 actors."""
from types import SimpleNamespace
import unittest

import numpy as np
from scipy.spatial.transform import Rotation

from face_v10_camera import aggregate,transform,project,GROUPS,STAGES


class CameraTests(unittest.TestCase):
    def test_registration_applies_rotation_and_translation(self):
        rec=dict(actor='m1',rotation_rad=[.24,.14,-.04],translation_mm=[2.,.2,-6.])
        camera=SimpleNamespace(C=np.array([0.,120.,1989.]),R=Rotation.from_euler('xyz',[.38,-.16,.22]).as_matrix())
        info=dict(seed_mm=[-52.,0.,45.],origin_mm=[2.,-14.,6.],
                  translation_mm=[.14,4.3,-.34],frame=Rotation.from_euler('xyz',[.03,-.34,.15]).as_matrix())
        points=np.random.default_rng(44).standard_normal((400,3))*.15
        pos,angles=transform(rec,camera,info,1810.)
        rotated=Rotation.from_euler('XYZ',angles,degrees=True).apply(points)+pos
        expected,_,_=project(rec,camera,info,1810.,points)
        np.testing.assert_allclose(rotated,expected,atol=1.e-11)

    def test_paired_statistics(self):
        def data(v):
            return dict(photo=dict(width_px=200.),stages={k:dict(error=dict(ok=True,mean_pp=v,regions_px={n:2.*v for n in GROUPS})) for k in STAGES})
        missing=data(80.)
        missing['stages']['v10']['error']['ok']=False
        summary=aggregate([data(1.),data(3.),missing])
        self.assertEqual(summary['qualified'],3)
        self.assertEqual(summary['paired'],2)
        self.assertTrue(all(v['mean_pp']==2. for v in summary['stages'].values()))
        self.assertEqual(summary['stages']['v9']['regions_pp']['mouth'],2.)

    def test_nonrigid_registration_rejected(self):
        rec=dict(actor='f1',rotation_rad=[0.]*3,translation_mm=[0.]*3)
        camera=SimpleNamespace(C=np.zeros(3),R=np.eye(3))
        info=dict(seed_mm=[0.]*3,origin_mm=[0.]*3,translation_mm=[0.]*3,frame=np.diag([2.,1.,1.]))
        with self.assertRaises(ValueError):
            transform(rec,camera,info,950.)


if __name__=='__main__':
    unittest.main()

"""Geometric unit tests on artificial cameras only. See result.json for measured evidence."""
import unittest
import numpy as np

from nose_calibrated import Camera, triangulate, score


def synthetic_rig():
    cameras={}
    for i,x in enumerate((-230., 230., 110., -80.)):
        cameras[str(i)]=Camera(C=np.array([x, 8.*i, 0.]),R=np.eye(3),f=1170.,
            pp=np.array([500.,402.]),k=np.array([.07,-.2,.04]),size=(1000,800))
    return cameras


class Calibrated(unittest.TestCase):
    def test_brown3_pixel_roundtrip(self):
        c=synthetic_rig()["0"]
        uv=np.array([[1.,2.],[999.,799.],[500.,400.],[131.,498.]])
        rays=c.rays(uv)
        np.testing.assert_allclose(np.linalg.norm(rays,axis=1),1.)
        np.testing.assert_allclose(c.project(c.C+1000*rays),uv,atol=1e-7)

    def test_noise_free_synthetic_point(self):
        cameras=synthetic_rig()
        x=np.array([15.,25.,1200.])
        obs={k:c.project(x) for k,c in cameras.items()}
        point,angle=triangulate(cameras,obs)
        self.assertGreater(angle,20)
        np.testing.assert_allclose(point,x,atol=1e-7)

    def test_holdout_cannot_change_fitted_point(self):
        cameras=synthetic_rig()
        x=np.array([.5,-2.,905.])
        fit={k:cameras[k].project(x) for k in ['0','1','2']}
        unchanged=score(cameras,fit,{'3':cameras['3'].project(x)})
        moved=score(cameras,fit,{'3':cameras['3'].project(x)+[3.,4.]})
        self.assertEqual(unchanged["obj_mm"],moved["obj_mm"])
        self.assertAlmostEqual(moved["holdout_px"],5.)
        with self.assertRaisesRegex(ValueError,'Holdout'):
            score(cameras,fit,{'0':[10.,10.]})

    def test_parallel_and_malformed_input(self):
        cameras=synthetic_rig()
        with self.assertRaisesRegex(ValueError,'parallax'):
            triangulate(cameras,{'0':[500.,402.],'1':[500.,402.]})
        for bad in ([np.nan,1.],[1000.,5.],[1.,-2.],[42.]):
            with self.assertRaises(ValueError):
                triangulate(cameras,{'0':[10.,20.],'1':bad})

    def test_impossible_camera(self):
        c=synthetic_rig()['1']
        with self.assertRaisesRegex(ValueError,"camera"):
            Camera(c.C,-np.eye(3),c.f,c.pp,c.k,c.size)


if __name__=='__main__':
    unittest.main()

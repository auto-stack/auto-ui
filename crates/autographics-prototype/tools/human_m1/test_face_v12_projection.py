"""No detector, GPU, scan assets or prior captures required."""
import unittest
import numpy as np

from face_v12_projection import (project,matrix,rig,intersections,line_residual,edges,PLAN)
from face_v12_measure import depth
from face_v12_shape import basis,BOUNDS,delta
from nose_views import CENTRES


class ProjectionTests(unittest.TestCase):
    def test_axes_and_camera(self):
        for k in ('f1','m1'):
            for yaw in PLAN['review_angles']:
                cam=rig(k,yaw)
                params=matrix(k,cam)
                centre=(np.asarray(cam['target'])-CENTRES[k])*1000.
                uv,z=project(np.array([centre,centre+[0,1.,0]]),params)
                np.testing.assert_allclose(uv[0],[512.,512.],atol=1e-9)
                np.testing.assert_allclose(z,1350.,atol=1e-8)
                self.assertLess(uv[1,1],uv[0,1])

    def test_scanline_edges(self):
        xy=np.array([[1.,1.],[9.,1.],[5.,9.],[14.,9.]])
        f=np.array([[0,1,2],[1,2,3]])
        e=edges(f)
        self.assertEqual(len(e),5)
        ys=np.array([1.,5.,7.])
        np.testing.assert_allclose(intersections(xy,e,ys),[[1.,9.],[3.,11.5],[4.,12.75]])
        ref=dict(u=ys/10.,line=np.zeros((3,2)))
        for name,n in [('front',2),('oblique',1),('profile',1)]:
            err,_=line_residual(xy,e,[0.,0.,10.],ref,name)
            self.assertEqual(err.shape,(3,n))
            np.testing.assert_allclose(err[:,0],[10,30,40])

    def test_perspective_z_and_winding(self):
        p=np.array([[1.25,1.25],[1.25,9.25],[9.25,1.25]])
        z=np.array([2.,4.,8.])
        front=np.array([[0,1,2]])
        d=depth(p,z,front)
        self.assertAlmostEqual(d[1,1],.5/2+.25/4+.25/8)
        self.assertFalse(depth(p,z,front[:,::-1]).any())
        self.assertAlmostEqual(depth(np.vstack([p,p]),np.r_[z,np.ones(3)],
                                     np.vstack([front,front+3]))[1,1],1.)

    def test_transfer(self):
        p=np.zeros((521,3))
        p[:4]=[[52.,-5.,-30.],[-52.,-5.,-30.],[0.,-4.,-30.],[52.,-5.,-30.]]
        mask=np.ones(len(p),bool)
        mask[3]=False
        d=delta(basis(p,mask),BOUNDS)
        self.assertGreater(d[0,0],0.)
        np.testing.assert_allclose(d[0],d[1]*[-1.,1.,1.])
        self.assertFalse(d[2:].any())
        self.assertLess(np.linalg.norm(d,axis=1).max(),5.2)


if __name__=='__main__':
    unittest.main()

"""V14 skin bounds, seam preservation and photometry of uniform images."""
import unittest
import numpy as np

from face_v14_skin import SPEC,fields,check,optics,accents
from face_v14_skin_review import detail
from face_v11_skin import H,W
from mv_measure import read_json


class SkinTests(unittest.TestCase):
    def test_configuration(self):
        cfg=read_json(SPEC)
        for k in ('f1','m1'):
            c=cfg[k]
            check(c)
            for bad in (dict(oil=-1.),dict(scatter=float('nan')),dict(flush=True),
                        dict(smooth=1.2),dict(scale=[1.,1.]),dict(extra=1.)):
                with self.assertRaises(ValueError):
                    check(dict(c,**bad))

    def test_anchors(self):
        p=np.array([[0.,-35.,1.],[31.,36.,-10.],[38.,9.,-14.],[0.,9.,1.],[0.,-60.,-120.]])
        w,cheek,tip,oil,temple,orbit=fields(p,-35.)
        self.assertEqual(w[0],0.)
        self.assertEqual(w[1],0.)
        self.assertEqual(w[-1],0.)
        self.assertEqual(w[2],1.)
        self.assertGreater(cheek[2],cheek[3])
        self.assertGreater(oil[3],oil[2])
        for a,b in zip(fields(p,-35.),fields(p*[-1.,1.,1.],-35.)):
            np.testing.assert_allclose(a,b)

    def test_lip_isolation(self):
        p=np.array([[0.,-35.,-2.],[20.,-36.,-3.],[40.,12.,-2.],[0.,-35.,-96.]])
        lip,rim,cheek=accents(p,-35.)
        np.testing.assert_array_equal(lip[[0,2,3]],[1.,0.,0.])
        self.assertEqual(rim[0],0.)
        self.assertGreater(rim[1],.2)
        self.assertGreater(cheek[2],cheek[1])

    def test_orm_protection(self):
        alb=np.full((2048,2048,4),155,np.uint8)
        orm=np.full((1024,1024,4),185,np.uint8)
        p=np.broadcast_to([0.,9.,1.],(H,W,3))
        report=optics(p,np.ones((H,W)),-35.,read_json(SPEC)['f1'],alb,orm)
        self.assertGreater(report['changed_orm'],0)
        self.assertLess(report['t_roughness'][1],report['t_roughness'][0])
        self.assertTrue((orm[493:566,913:954]==185).all())
        self.assertTrue((orm[:,:,:1]==185).all())
        self.assertTrue((orm[:320]==185).all())
        self.assertTrue((alb==155).all())

    def test_flat_bands(self):
        for v in detail(np.full((1024,1024,3),147,np.uint8)).values():
            self.assertAlmostEqual(v['fine_sd'],0.)
            self.assertAlmostEqual(v['mean'],147.)


if __name__=='__main__':
    unittest.main()

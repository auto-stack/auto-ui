"""Analytic checks of the V7 orbital chart without private face data."""
import unittest
import numpy as np

from face_v7_eyes import socket,iris,polar_move,tissue,brow_tone
from surface import eye_mesh


class OrbitalTests(unittest.TestCase):
    def setUp(self):
        self.centre=np.array([31.,37.,-26.])
        self.p,self.n,_,_=eye_mesh(self.centre,14.)

    def test_unknown_order_globe(self):
        centre,r=socket(self.p[::-1])
        np.testing.assert_allclose(centre,self.centre,atol=1e-9)
        self.assertAlmostEqual(r,14.)
        damaged=self.p.copy()
        damaged[0,2]+=.1
        with self.assertRaises(ValueError):
            socket(damaged)

    def test_pupil_and_limbus(self):
        angle=np.array([0.,.32,.43,.69])
        n=np.stack((np.sin(angle),np.zeros_like(angle),np.cos(angle)),axis=1)
        pupil,stroma,limbus,sclera=iris(n)[:,0]
        self.assertTrue(0.<pupil<limbus<stroma<sclera)
        colors=iris(self.n)
        self.assertTrue(np.isfinite(colors).all() and colors.min()>0. and colors.max()<1.)

    def test_nested_spheres(self):
        p=self.p-self.centre
        q=p+polar_move(p,np.sin(p[:,0]),np.cos(p[:,1]))
        np.testing.assert_allclose(np.linalg.norm(q,axis=1),14.,atol=1e-10)
        np.testing.assert_allclose(polar_move(p,0.,0.),0.,atol=1e-10)

    def test_lid_recruitment(self):
        v=np.array([[0.,4.4,np.sqrt(14**2-4.4**2)],[0.,-4.,np.sqrt(14**2-4.**2)],
                    [0.,-10.,15.],[0.,-28.,14.],[-28.,0.,14.]])
        for female in (True,False):
            rest,extra,shade=tissue(v,female)
            self.assertLess(extra[0,1],0.)
            self.assertGreater(extra[1,1],1.)
            self.assertGreater(extra[2,2],0.)
            np.testing.assert_allclose(np.linalg.norm((v+rest+extra)[:2],axis=1),14.)
            np.testing.assert_allclose(rest[3:],0.,atol=1e-10)
            np.testing.assert_allclose(extra[3:],0.,atol=1e-10)
            np.testing.assert_array_equal(shade[3:],1.)

    def test_ribbon_registration(self):
        x,y=np.meshgrid(np.arange(90),np.arange(7))
        p=np.column_stack([x.ravel(),y.ravel(),x.ravel()*.01])
        gray=brow_tone(p,True).reshape(x.shape)
        self.assertLess(gray[3].mean(),gray[0].mean())
        np.testing.assert_allclose(gray.ravel()[::-1],brow_tone(p[::-1],True))
        with self.assertRaises(ValueError):
            brow_tone(p[p[:,0]!=72],True)


if __name__=="__main__":
    unittest.main()

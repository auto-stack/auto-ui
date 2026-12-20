"""Synthetic-only checks for paired neutral XYZ reconstruction."""
import unittest

import numpy as np

from face_v156_paired import BASE, CONFIG, increments, move, split


class PointPlane(unittest.TestCase):
    def setUp(self):
        x,y=np.meshgrid(np.arange(-100.,101.),np.arange(-100.,101.))
        self.grid=np.stack((x,y,.19*x-.13*y-12.),axis=2)
        self.hidden=split(self.grid,2)
        self.eyes=np.array([[-29.,31.,-24.],[29.,31.,-24.]])

    def test_poison(self):
        target=self.grid.copy()
        target[...,2]+=.5
        one=increments(self.grid,target,self.hidden,self.eyes)
        target[self.hidden,2]=12345.
        two=increments(self.grid,target,self.hidden,self.eyes)
        np.testing.assert_array_equal(one,two)
        # Positive depth offset on a plane tilting right and down.
        center=one[CONFIG['half'],CONFIG['half']]
        self.assertTrue(center[0]<0 and center[1]>0 and center[2]>0)
        np.testing.assert_array_equal(move(self.eyes,self.eyes,one),self.eyes)

    def test_invalid_recipe(self):
        n=2*CONFIG['half']+1
        for shape,dtype,value in [((n,n,3),float,1),((n,n,3),int,1201),((n,n,2),int,0)]:
            with self.assertRaises(ValueError):
                move(self.eyes,self.eyes,np.full(shape,value,dtype=dtype))

    def test_constant_identity(self):
        ticks=increments(self.grid,self.grid,self.hidden,self.eyes)
        self.assertFalse(ticks.any())

    def test_disjoint_spatial_holdouts(self):
        merged=sum(split(self.grid,fold).astype(int) for fold in range(BASE['scan_split']['modulus']))
        self.assertTrue((merged==1).all())


if __name__=='__main__':
    unittest.main()

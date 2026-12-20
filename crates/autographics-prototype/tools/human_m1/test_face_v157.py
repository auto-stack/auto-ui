"""Independent fixtures for the lower-face volume, lighting and recipe validation."""
import unittest
import numpy as np

from face_v157_jaw import config, check, shift
from face_v157_lights import setup,solve
from face_v157_delivery import rebuild
from face_v157 import folder


class PortraitTests(unittest.TestCase):
    def test_bounds(self):
        for k in ('m1','f1'):
            check(config(k))
            check(dict(config(k,True),guard=True))
        for pair in [dict(jaw=-.1),dict(guard=1),dict(lift=np.inf),dict(chin=np.nan),dict(unknown=1)]:
            with self.assertRaises(ValueError): check(dict(config('m1'),**pair))
        with self.assertRaises(ValueError): folder('m1','../x')
        with self.assertRaises(ValueError): next(rebuild({'actor':'other'}))

    def test_skin_and_seams(self):
        p=np.array([[0.,0.,0.],[0.,-51.,-20.],[0.,-51.,-20.],[0.,-51.,-20.],
                    [22.,-26.,-25.],[0.,-32.,-13.],[1.,-120.,-40.]])
        skin=np.array([1,1,1,0,1,1,1],bool)
        grid=np.ones((169,169))
        q=shift(p,grid,config('f1'),skin)
        np.testing.assert_array_equal(q[[0,3,6]],0.)
        np.testing.assert_array_equal(q[1],q[2])
        self.assertGreater(q[1,2],0.)
        limited=shift(p,grid,dict(config('m1',True),guard=True),skin)
        np.testing.assert_array_equal(limited[[0,1,2,3,5,6]],0.)
        self.assertGreater(limited[4,2],0.)

    def test_illumination(self):
        samples=np.full((5,28),75.)
        for i in range(4):
            samples[i+1,i*7:i*7+7]=150.
        coeff=solve(samples,samples[2])
        self.assertGreater(coeff[1],25.)
        self.assertLess(sum(coeff)-coeff[1],.01)
        env={'exposure':.98,'lights':[]}
        self.assertEqual(len(setup(env,coeff)['lights']),4)
        self.assertEqual(env['lights'],[])
        for values in [[1.,-1.,1.,1.],[99.,0.,0.,0.],[np.nan,0.,0.,0.]]:
            with self.assertRaises(ValueError): setup(env,values)
        with self.assertRaises(ValueError): solve(samples[:4],samples[0])

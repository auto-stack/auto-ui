"""Reference-independent tests of expression coupling and motion compensation."""
import unittest

import numpy as np

from face_v158_drive import couple,solve,SELECT
from face_v158_field import field


class TransferTests(unittest.TestCase):
    def test_full_smile(self):
        q=np.zeros(len(SELECT))
        q[1]=1.
        q[2]=.26
        x=couple(q)
        self.assertEqual(x[2],0.)
        self.assertEqual(x[1],1.)
        q[1]=0.
        np.testing.assert_array_equal(couple(q),q)

    def test_nonnegative(self):
        a=np.tile(np.eye(len(SELECT)),(5,1))
        x=solve(a,np.ones(len(a)))
        self.assertTrue(np.all(x>=0.))
        self.assertLessEqual(x.sum()-x[2],1.00001)
        with self.assertRaises(ValueError): solve(a,np.full(len(a),np.nan))

    def test_compensation(self):
        q=np.array([[0.,-12.,-20.],[0.,-110.,0.],[0.,20.,-100.],[0.,-12.,-20.]])
        samples=np.eye(3)
        result=field(q,samples,np.ones_like(samples)*20.)
        np.testing.assert_allclose(result[[1,2]],0.)
        np.testing.assert_allclose(result[0],result[3])
        self.assertGreater(np.linalg.norm(result[0]),1.)
        self.assertLessEqual(np.linalg.norm(result[0]),6.)
        np.testing.assert_allclose(field(q,samples,np.zeros_like(samples)),0.)

"""Small deterministic fixtures, no scans or renderer required."""
import unittest
import numpy as np

from face_v156_motion import IDS, predict, train
from face_v156_rig import START, PITCH, NODES, SETUP, check, kernel, sample, weights
from face_v156_shell import safe_field
from face_v156_export import rebuild
from face_v156_skin import retune


class StatisticalControls(unittest.TestCase):
    def test_zero_and_full(self):
        average=np.zeros((max(IDS)+1,3))
        average[IDS]=np.arange(18).reshape(-1,3)/4
        bank=train(np.stack([average*.9,average*1.1]))
        for scale in (0.,.3,1.):
            low,full,g=predict(bank,scale*average[IDS])
            self.assertAlmostEqual(scale,g)
            np.testing.assert_allclose(full,average*scale,atol=1.e-7)
            np.testing.assert_allclose(low,full,atol=1.e-7)

    def test_reject_invalid(self):
        with self.assertRaises(ValueError): train(np.zeros((2,max(IDS)+1,3)))
        for q in [np.full((6,3),np.nan),np.ones((5,3))]:
            with self.assertRaises(ValueError): predict({},q)
        for cfg in [dict(jaw=1.1),dict(orbit=np.nan),dict(lock=1),dict(smile=-.1),dict(bad=0)]:
            with self.assertRaises(ValueError): check(dict(SETUP['f1'],**cfg))
        with self.assertRaises(ValueError): next(rebuild({'actor':'../m1'}))
        with self.assertRaises(ValueError): retune(None,None,None,0,0,{'diffuse':True})

    def test_grid(self):
        fields=np.indices(NODES).transpose(1,2,3,0).astype(float)
        q=np.array([[10.25,15.5,20.6],[24.,22.,15.]])
        np.testing.assert_allclose(sample(kernel(fields),START+PITCH*q),q,atol=2.e-6)
        center=np.array([[32.,30.,-23.]])
        self.assertEqual(weights(center,center,SETUP['f1'])[0],0.)

    def test_motion(self):
        p=np.array([[0.,0.,-2.],[3.,0.,-2.],[0.,3.,-2.]])
        f=np.array([[0,1,2]])
        raw=np.array([[0.,0.,0.],[-4.,0.,0.],[0.,0.,0.]])
        d,info=safe_field(p,f,raw)
        self.assertEqual(info['raw_flips'],1)
        self.assertGreater(info['min_projected_ratio'],.42)
        for t in np.linspace(0,1,101):
            a,b,c=p+t*d
            self.assertGreater(np.cross(b-a,c-a)[2],.42*9.)

"""Small synthetic tests. No photographs, external weights or GPU required."""
import unittest

import numpy as np
from nose_photo_fit import frame
from nose_portrait import micro_normal, png
from nose_stereo import cost, decode, domain, patch
from nose_lights4 import DIRECTIONS


class StereoChecks(unittest.TestCase):
    def test_plane_recovery(self):
        step=np.arange(-6,6,.25)
        scores=np.broadcast_to(1.-(step-1.25)**2,(8,12,len(step))).copy()
        scores[4,5]=.1  # no local evidence, retain separately as unsupported
        z,valid=decode(scores,step)
        self.assertLess(np.abs(z-1.25).max(),.01)
        self.assertEqual(valid.sum(),95)
        self.assertFalse(valid[4,5])

    def test_depth_endpoints_and_nonfinite(self):
        v=np.broadcast_to(np.arange(8.),(9,7,8)).copy()
        depth=np.arange(8.)
        z,valid=decode(v,depth)
        self.assertTrue((z==7.).all())
        self.assertFalse(valid.any())
        v[2,3,4]=np.inf
        with self.assertRaises(ValueError):
            decode(v,depth)

    def test_view_consensus(self):
        q=np.random.default_rng(143).uniform(0.,96.,(17,21))
        samples=np.stack([q,2*q,q*.7+10.,q+4.,255.-q])
        self.assertGreater(cost(samples).min(),.98)
        self.assertLess(cost(np.ones_like(samples)).max(),.01)

    def test_no_bridges_or_backwards_faces(self):
        for yaw in [0.,27.55]:
            plane,forward,_=domain([1.,0.,5.],yaw)
            surface=plane[:4,:4].copy()
            surface[:,2:]+=forward*4.
            mask=np.ones((4,4),bool)
            p,f=patch(surface,mask)
            self.assertEqual(len(f),12)
            x,y,z=p[f].transpose(1,0,2)
            self.assertTrue(((np.cross(y-x,z-x)@forward)>0.).all())
            np.testing.assert_allclose(frame(yaw)@forward,[0.,0.,1.],atol=1.e-10)
            mask[:,1]=False
            self.assertEqual(len(patch(surface,mask)[1]),6)

    def test_periodic_tile_and_channel_format(self):
        tile=micro_normal(123)
        self.assertFalse(tile.flags.writeable)
        for size in (256,1024):
            with self.assertRaises(ValueError):
                png(np.empty((size,size,4),np.float32))

    def test_studio_opening(self):
        for x,y,z in DIRECTIONS.values():
            self.assertGreater(1.4+8.7*y/max(abs(x),abs(z)),10.)


if __name__=="__main__":
    unittest.main()

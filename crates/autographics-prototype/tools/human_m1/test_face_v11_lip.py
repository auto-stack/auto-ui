"""V11 local lip controls and timing. No studio assets or GPU required."""
import unittest
from unittest.mock import patch
import numpy as np

from face_v10_motion import NAMES
from face_v11_lip import EXTRA,BEATS,controls,extend,profile,seam_normal


class LipTests(unittest.TestCase):
    def setUp(self):
        p=np.zeros((521,3))
        p[:,1]=-35.
        p[:7]=[[0.,-60.,-4.],[0.,-42.,3.],[21.,-35.,2.],[-21.,-35.,2.],
               [0.,-34.5,1.],[0.,-35.5,1.],[0.,23.,1.]]
        self.p=p
        self.skin=np.arange(len(p))!=7

    def test_profile(self):
        female=profile(self.p,self.skin,'f1')
        male=profile(self.p,self.skin,'m1')
        self.assertLess(female[0,2],-3.)
        self.assertLess(male[0,1],female[0,1])
        for change in (female,male):
            self.assertLess(change[1,2],-1.)
            self.assertAlmostEqual(change[2,0],-change[3,0])
            self.assertLess(np.linalg.norm(change[6:8]),1.e-9)
            q=self.p+change
            gap=q[4,1]-q[5,1]
            self.assertGreater(gap,0.)
            self.assertLess(gap,1.)

    def test_independent_controls(self):
        jaw=np.zeros_like(self.p)
        jaw[5,1]=-12.
        left,right,up,down=controls(self.p,self.skin,jaw)
        self.assertGreater(left[2,0],1.)
        self.assertLess(right[3,0],-1.)
        self.assertGreater(up[4,1],3.)
        self.assertLess(down[5,1],-3.)
        np.testing.assert_array_equal([left[3],right[2],up[5],down[4]],np.zeros((4,3)))
        for delta in (left,right,up,down):
            self.assertLess(np.linalg.norm(delta[6:8]),1.e-9)

    def test_occlusion_normals(self):
        n=np.tile([0.,.8,.6],(3,1))
        uv=np.array([[936.,529.],[936.,529.],[400.,429.]])/1024.
        corrected=seam_normal(n,np.array([1.,0.,1.]),uv)
        np.testing.assert_allclose(np.linalg.norm(corrected,axis=1),1.)
        self.assertLess(corrected[0,1],.5)
        np.testing.assert_array_equal(corrected[1:],n[1:])

    def test_timing(self):
        times=np.array([0.,1.,8.1],np.float32)
        values=np.zeros((3,len(NAMES)),np.float32)
        values[1,2]=1.
        targets=[dict(POSITION=3,NORMAL=4) for _ in NAMES]
        mesh=dict(primitives=[dict(targets=targets)],weights=[0.]*len(NAMES),
                  extras=dict(targetNames=list(NAMES)))
        samplers=[dict(input=0,output=i) for i in (1,2)]
        doc=dict(meshes=[mesh],animations=[dict(samplers=samplers)],
                 accessors=[{} for _ in range(5)],bufferViews=[])
        streams={}
        with patch('face_v11_lip.channel',return_value=np.tile([0.,0.,0.,1.],(3,1))):
            extend(doc,None,streams,(times,values))
        self.assertEqual(mesh['extras']['targetNames'],list(NAMES+EXTRA))
        self.assertEqual(len(mesh['weights']),len(targets))
        timeline=streams[0].ravel()
        self.assertTrue((np.diff(timeline)>0.).all())
        np.testing.assert_array_equal(timeline[:3],times)
        np.testing.assert_allclose(timeline[3::2],list(BEATS.values()))
        self.assertAlmostEqual(timeline[-1],11.3,places=5)
        keys=streams[2].reshape(-1,len(targets))
        np.testing.assert_array_equal(keys[:3,:len(NAMES)],values)
        self.assertFalse(keys[:3,len(NAMES):].any())
        self.assertFalse(keys[3:,:len(NAMES)].any())
        np.testing.assert_array_equal(keys[3::2,len(NAMES):],np.eye(len(EXTRA)))
        self.assertFalse(keys[4::2].any())


if __name__=='__main__':
    unittest.main()

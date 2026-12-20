"""Portable V10 motion tests. No scan, camera or GPU required."""
import unittest
import numpy as np
from face_v10_motion import aim,look,incisors,NAMES,BEATS
from face_v10_model import animate
from face_v10_compare import flat
from face_v10_perform import project
from face_v8_topology import edge_audit
from surface import normals
from unittest.mock import patch


class MotionTests(unittest.TestCase):
    def test_performance_limits(self):
        with patch('face_v10_perform.marks',return_value={'tip':0}), \
                patch('face_v10_perform.LANDMARKS',{'tip':0}):
            axis=np.array([[2.,0.,0.]])
            self.assertAlmostEqual(project('au12',axis,axis*.7,.5),.35)
            self.assertEqual(project('au27',axis,axis*8.,1.),1.)
            self.assertEqual(project('au12',axis,-axis,1.),0.)
            self.assertEqual(project('au43',axis,axis*.1,.75),.75)
            with self.assertRaises(ValueError):
                project('au12',axis,axis,float('nan'))

    def eyes(self):
        rng=np.random.default_rng(9)
        unit=rng.normal(size=(101,3))
        offsets=14.*unit/np.linalg.norm(unit,axis=1)[:,None]
        p=np.vstack([offsets+[-30.,32.,-24.],offsets+[30.,32.,-24.],[29.,38.,-9.]])
        ball=np.arange(len(p))<202
        return p,ball,np.zeros((len(p),2)),np.ones_like(p)

    def test_dual_eye_projection(self):
        p,ball,uv,col=self.eyes()
        sockets=aim(p,ball,uv,col,False)
        for side,(c,r) in sockets.items():
            self.assertAlmostEqual(r,14.)
            ids=ball&(side*p[:,0]>0.)
            np.testing.assert_allclose((uv[ids]-[.70,.045])*500.,(p[ids]-c)[:,:2],atol=1.e-8)
        np.testing.assert_allclose(col[ball,0],.5)
        self.assertTrue((col[~ball]==1.).all())

    def test_negative_cornea_calibration(self):
        p,ball,uv,col=self.eyes()
        p[2,2]-=40.
        with self.assertRaises(ValueError):
            aim(p,ball,uv,col,False)

    def test_aim_rigid_and_follow(self):
        p,ball,uv,col=self.eyes()
        sockets=aim(p,ball,uv,col,True)
        blink=np.zeros_like(p)
        blink[-1,1]=-6.
        for angle in (-8.,11.):
            m=look(p,ball,blink,sockets,angle,-9.)
            for side,(c,r) in sockets.items():
                ids=ball&(side*p[:,0]>0.)
                np.testing.assert_allclose(np.linalg.norm((p+m)[ids]-c,axis=1),r,atol=1.e-8)
            self.assertLess(m[-1,1]*angle,0.)
            self.assertLess(abs(m[-1,1]),2.)

    def test_lower_arch_watertight(self):
        p=np.zeros((521,3))
        p[1,1]=-36.
        p[2,2]=-19.
        for actor in ('f1','m1'):
            q,f,c=incisors(p,[1],[2],actor)
            self.assertEqual(len(q),1212)
            self.assertLess(q[:,1].max(),-36.)
            self.assertGreater(q[:,2].max(),-19.)
            self.assertGreater(c[:,0].max(),c[:,0].min())
            audit=edge_audit(f)
            self.assertEqual(audit['nonmanifold']+audit['inconsistent'],0)
            self.assertTrue((np.linalg.norm(normals(q,f),axis=1)>.99).all())
            self.assertGreater(np.einsum('ij,ij->',q[f[:,0]],np.cross(q[f[:,1]],q[f[:,2]])),0)

    def test_timing_and_animation(self):
        t=np.array([0.,1.,4.8])
        values=np.eye(3,4)
        r=dict(input=0,output=1)
        w=dict(input=0,output=2)
        targets=[dict(POSITION=3,NORMAL=4) for _ in range(4)]
        mesh=dict(primitives=[dict(targets=targets)],weights=[0.]*4,extras=dict(targetNames=list(NAMES[:4])))
        doc=dict(meshes=[mesh],animations=[dict(samplers=[r,w])],accessors=[{} for _ in range(5)],bufferViews=[])
        streams={}
        with patch('face_v10_model.channel',return_value=np.tile([0.,0.,0.,1.],(3,1))):
            animate(doc,None,streams,(t,values))
        self.assertEqual(mesh['extras']['targetNames'],list(NAMES))
        self.assertEqual(len(streams[1]),len(t)+len(BEATS))
        self.assertTrue((np.diff(streams[0].ravel())>0).all())
        keys=streams[2].reshape(-1,len(NAMES))
        np.testing.assert_array_equal(keys[:3,:4],values)
        self.assertTrue((keys.sum(1)<=1.).all())
        self.assertEqual(keys[-1].sum(),0.)
        self.assertTrue((keys[:,4:].max(0)==1.).all())

    def test_optical_control_rejects_missing_eye_chart(self):
        with patch('face_v10_compare.parse',return_value=(
                dict(meshes=[dict(primitives=[dict(attributes=dict(TEXCOORD_0=1))])]),None)), \
                patch('face_v10_compare.channel',return_value=np.zeros((11,2))):
            with self.assertRaises(ValueError):
                flat(b'')


if __name__=='__main__':
    unittest.main()

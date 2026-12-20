"""Analytical tests for refinement, blink timing and supported face parameters."""
from itertools import product
import unittest

import numpy as np

from face_v8_model import blink_channel,check,preset
from face_v8_topology import rings,edge_audit


class Face8(unittest.TestCase):
    def test_all_triangle_cases(self):
        p=np.array([[0.,0.,0.],[2.,0.,0.],[0.,1.5,0.]])
        f=np.array([[0,1,2]])
        for bits in product([False,True],repeat=3):
            mask=np.array(bits)
            edge,children,_=rings(p,f,lambda _:mask)
            q=np.vstack([p,p[edge].mean(1)])
            a,b,c=q[children].transpose(1,0,2)
            area=np.cross(b-a,c-a)[:,2]/2
            self.assertTrue((area>0.).all())
            self.assertAlmostEqual(area.sum(),1.5)
            self.assertEqual(len(children),1+mask.sum())

    def test_adjacent_conforming(self):
        p=np.array([[0.,0.,0.],[2.,0.,0.],[1.,1.,0.],[1.,-1.,0.]])
        f=np.array([[0,1,2],[1,0,3]])
        edge,out,_=rings(p,f,lambda ab:(ab[:,0]==0)&(ab[:,1]==1))
        self.assertEqual(edge.tolist(),[[0,1]])
        self.assertEqual((out==4).sum(),4)
        self.assertEqual(edge_audit(f),edge_audit(out))

    def test_bad_winding(self):
        self.assertEqual(edge_audit(np.array([[0,1,2],[0,1,3]]))["inconsistent"],1)

    def test_blink_track(self):
        time=np.array([[1.8],[2.4],[3.]],dtype="<f4")
        rotations=np.tile(np.array([0.,0.,0.,1.],"<f4"),(3,1))
        weights=np.array([[1.,0.,0.],[0.,0.,0.],[0.,1.,0.]],"<f4")
        blocks=[time,rotations,weights]
        raw=b"".join(x.tobytes() for x in blocks)
        acc=[dict(componentType=5126,count=n,bufferView=i) for i,n in enumerate([3,3,9])]
        lengths=[x.nbytes for x in blocks]
        views=[dict(byteOffset=sum(lengths[:i]),byteLength=n) for i,n in enumerate(lengths)]
        doc=dict(meshes=[dict(primitives=[dict(targets=[{"POSITION":1,"NORMAL":1}])],
                              weights=[0.]*3,extras=dict(targetNames=["jaw","smile","gaze"]))],
                 accessors=acc,bufferViews=views,animations=[dict(samplers=[
                     dict(input=0,output=1),dict(input=0,output=2)])])
        data={}
        blink_channel(doc,raw,data)
        t=data[0].ravel()
        w=data[2].reshape(-1,4)
        self.assertEqual(len(t),5)
        for i in range(3):
            np.testing.assert_allclose(w[:,i],np.interp(t,time.ravel(),weights[:,i]),atol=1e-6)
        self.assertEqual(w[:,3].tolist(),[0.,0.,1.,0.,0.])

    def test_controls(self):
        for key in ("f1","m1"):
            c=preset(key)
            check(c)
            for value in (float("nan"),True,999.):
                with self.assertRaises(ValueError):
                    check(dict(c,chin=value))
            with self.assertRaises(ValueError):
                check(dict(c,unused=1.))


if __name__=="__main__":
    unittest.main()

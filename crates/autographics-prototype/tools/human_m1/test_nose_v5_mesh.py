"""V5 annular connectivity, anatomical constraints and local residual checks."""
import unittest
import numpy as np

from nose_v5_mesh import DEFAULTS,CUTS,lining,split_faces,stitch
from nose_v5_basis import local_pca,K
from nose_v5_shape import section
from nose_v5_report import validate_controls
from nose_anatomy import LIMITS


def cylinders(stride=4):
    n=12*stride
    count=8*stride
    angle=np.arange(n)*2*np.pi/n
    t=np.arange(count)/stride-1.
    points=[]
    groups=[]
    for x in (-5.,5.):
        ring=np.c_[x+np.cos(angle),angle*0,np.sin(angle)]
        shift=len(points)
        for i in range(count):
            points.extend(ring+[0.,t[i],0.])
            a=shift+i*n+np.arange(n)
            b=np.roll(a,-1)
            if i+1<count:
                groups.extend([np.c_[a,b,b+n],np.c_[a,b+n,a+n]])
    return np.asarray(points),np.vstack(groups),np.tile(np.repeat(t,n),2)


def boundary(tri):
    directed=np.c_[tri.ravel(),np.roll(tri,-1,axis=1).ravel()]
    edges=set(map(tuple,directed))
    if len(edges)!=len(directed):
        raise ValueError("nonmanifold")
    return {(a,b) for a,b in edges if (b,a) not in edges}


class MeshTests(unittest.TestCase):
    def test_both_resolutions(self):
        for stride in (4,8):
            p,f,level=cylinders(stride)
            base,edge,streams=split_faces(f,level,stride,len(p))
            q=np.vstack([p,p[edge].mean(1)])
            tri=stitch(base,streams,q)
            self.assertEqual(len(edge),2*len(CUTS)*24*stride)
            self.assertEqual(len(tri),len(f)+2*len(edge))
            self.assertEqual(boundary(f),boundary(tri))
            a,b,c=q[tri].transpose(1,0,2)
            self.assertGreater(np.linalg.norm(np.cross(b-a,c-a),axis=1).min(),0.)

    def test_seams_and_bad_cuts(self):
        p,f,t=cylinders()
        for faces,cuts in [(f[1:],CUTS),(f,(.02,.11))]:
            with self.assertRaises(ValueError):
                split_faces(faces,t,4,len(p),cuts)

    def test_lining(self):
        p,_,t=cylinders()
        centers=np.array([[-5.,0.,0.],[5.,0.,0.]])
        d=lining(p,t,centers,DEFAULTS)
        self.assertTrue(np.isfinite(d).all())
        self.assertGreater(np.max(abs(d)),.08)
        for value in (False,2.,float("nan")):
            with self.assertRaises(ValueError):
                lining(p,t,centers,dict(DEFAULTS,pocket=value))

    def test_cut(self):
        face=np.array([[0,1,2]])
        plane=np.array([[-1.,0.,0.],[1.,2.,0.],[1.,0.,2.]])
        actual=section(plane,face,0)
        self.assertEqual(actual,[[[1.,0.],[0.,1.]]])
        self.assertEqual(section(plane,face,1.2),[])

    def test_control_contract(self):
        axes=dict.fromkeys(LIMITS,0.)
        sample=dict(version=5,parameters=dict(axes,residual=[0.]*K,lining=DEFAULTS))
        validate_controls(sample,"test")
        for key,bad in (("residual",[0.]*(K-1)),("residual",[2.51]*K),
                        ("lining",dict(DEFAULTS,roll=3.)),("sill",True)):
            with self.assertRaises(ValueError):
                validate_controls(dict(sample,parameters=dict(sample["parameters"],**{key:bad})),"test")

    def test_donor_pca(self):
        X=np.random.default_rng(37).normal(size=(11,60))
        area=np.linspace(.2,1.2,60)
        taper=np.linspace(0.,1.,60)
        p,retained=local_pca(X,area,taper)
        self.assertEqual(p.shape,(60,6))
        self.assertTrue(0.<retained<1.)
        self.assertFalse(p[0].any())
        self.assertTrue((p[abs(p).argmax(0),np.arange(6)]>0).all())
        gram=p.T@(area[:,None]*p)
        np.testing.assert_allclose(gram,np.diag(np.diag(gram)),atol=1.e-10)
        with self.assertRaises(ValueError):
            local_pca(np.ones_like(X),area,taper)


if __name__=="__main__":
    unittest.main()

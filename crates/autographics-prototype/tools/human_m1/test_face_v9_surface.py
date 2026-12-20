"""Small deterministic unit tests for the V9 surface bake. No research data required."""
import unittest
import numpy as np

from face_v9_surface_eye import cap,snell,cornea
from face_v9_surface_rings import circuit
from face_v9_surface_tissue import oral,bristles
from face_v8_topology import edge_audit
from nose_v5_mesh import stitch
from surface import normalize


class OrbitalSurfaceTests(unittest.TestCase):
    def test_cap_slope_and_apex(self):
        t=np.linspace(-.6,.6,1001)
        v=np.c_[np.sin(t),np.zeros_like(t),np.cos(t)]
        q,n=cap(v,14.)
        np.testing.assert_allclose(q[500],[0.,0.,14.73])
        np.testing.assert_allclose(q[[0,-1]],14.*v[[0,-1]])
        np.testing.assert_allclose(np.linalg.norm(n,axis=1),1.,atol=1.e-12)
        derivative=normalize(q[2:]-q[:-2])
        self.assertLess(np.abs(np.sum(derivative*n[1:-1],axis=1)).max(),.002)

    def test_refracted_rays(self):
        x=np.array([-3.,0.,3.])
        p,n=cap(np.c_[x,x*0,np.sqrt(196.-x**2)]/14.,14.)
        hit=snell(p,n,14.)
        self.assertTrue(0.<hit[2,0]<x[2])
        np.testing.assert_allclose(hit,-hit[::-1],atol=1.e-12)

    def test_gaze_is_rigid(self):
        center=np.array([33.,36.,-21.])
        p=14.*normalize(np.random.default_rng(40).normal(size=(500,3)))+center
        rotation=np.array([[0.,0.,-1.],[0.,1.,0.],[1.,0.,0.]])
        q=(p-center)@rotation+center
        neutral,turned,n,nt,color=cornea(p,q,center,14.)
        pivot=center-[0.,0.,.59]
        np.testing.assert_allclose((neutral-pivot)@rotation,turned-pivot,atol=1.e-12)
        np.testing.assert_allclose(n@rotation,nt,atol=1.e-12)
        self.assertTrue(np.isfinite(color).all())
        with self.assertRaises(ValueError):
            cornea(p,q*1.2,center,14.)

    @staticmethod
    def chart():
        t=np.arange(96)*np.pi/48.
        xy=np.c_[np.cos(t),np.sin(t)]
        p=np.vstack([np.c_[r*xy,np.zeros_like(t)] for r in (1.,3.)])
        i=np.arange(96)
        j=(i+1)%96
        f=np.vstack([np.c_[i,i+96,j],np.c_[j,i+96,j+96]])
        return p,f,np.linalg.norm(p,axis=1)-1.86,np.ones(len(p),bool)

    def test_contour_closes_and_stitches(self):
        p,f,level,skin=self.chart()
        hit,e,u,(i,j,k,r,s)=circuit(p,f,level,skin,0.)
        self.assertEqual(len(e),192)
        self.assertTrue((np.bincount(np.r_[r,s])==2).all())
        self.assertTrue(np.all((u>=.22)&(u<=.78)))
        v=np.vstack([p,p[e[:,0]]*(1.-u[:,None])+p[e[:,1]]*u[:,None]])
        refined=stitch(np.delete(f,hit,axis=0),(i,j,k,r+len(p),s+len(p)),v)
        self.assertEqual(edge_audit(refined),edge_audit(f))

    def test_contour_rejects_open_arc(self):
        p,f,level,skin=self.chart()
        with self.assertRaises(ValueError):
            circuit(p,f[2:],level,skin,0.)

    def test_oral_boundaries(self):
        p=np.array([[0.,-7.,0.],[10.,-13.,1.],[9.,-72.,0.],[2.,-37.,-63.],[61.,-38.,0.]])
        for female in (True,False):
            np.testing.assert_array_equal(oral(p,-38.,female),p)
            a=np.array([[0.,-38.1,-1.],[0.,-38.,-1.]])
            out=oral(a,-38.,female)
            self.assertGreater(out[1,1],out[0,1])

    def test_fibre_attachment(self):
        t=np.repeat(np.arange(90),7)
        y=np.tile(np.arange(7),90)
        p=np.c_[t*.5,y*.8,np.zeros(630)]
        offset=np.array([1.4,2.,.3])
        n=np.tile([0.,0.,1.],(630,1))
        skin,f,ns,rgb=bristles(np.arange(630),1,'f1',np.array([p,p+offset]),n)
        np.testing.assert_allclose(skin[0]+offset,skin[1],atol=1.e-12)
        self.assertEqual(f.max()+1,len(ns))
        self.assertTrue(np.all((rgb>0.)&(rgb<1.)))


if __name__=='__main__':
    unittest.main()

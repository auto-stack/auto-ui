"""Local motion invariants; no scans, assets or GPU needed."""
import unittest

import numpy as np
from scipy.spatial.distance import pdist

from face_v159_tissue import (config_for, twist_lower, activation, cheek_field, couple, TARGETS)
from face_v159_tissue_review import controls
from face_v159_tissue_track import margins,UPPER,LOWER,rigid_rms
from face_v159_rigid import grid,clearance,translation_modes


class TissueTests(unittest.TestCase):
    def test_parameters(self):
        for k in ('f1','m1'):
            cfg=config_for(k)
            self.assertEqual(cfg,config_for(k,cfg))
            for key,val in (('cheek',-1.),('cushion',np.nan),('hinge_deg',3.01),('seat_mm',True),
                            ('spread',np.inf),('fold',1.1),('squint',-0.01),('unknown',1)):
                with self.assertRaises(ValueError):
                    config_for(k,dict(cfg,**{key:val}))
        with self.assertRaises(ValueError): config_for('external')

    def test_lower_rigidity(self):
        q=np.random.default_rng(36).normal(size=(16,3))
        arch=np.arange(9)
        move=twist_lower(q,arch,2.12)
        np.testing.assert_allclose(pdist(q[arch]+move[arch]),pdist(q[arch]))
        np.testing.assert_array_equal(move[9:],0.)
        np.testing.assert_allclose(move[arch].mean(0),0.,atol=1.e-13)
        np.testing.assert_array_equal(twist_lower(q,arch,0.),0.)

    def test_smile_blink_budget(self):
        raw=np.eye(len(TARGETS))
        np.testing.assert_allclose(couple(raw),raw)
        for motion in (0,1,7,9,10):
            demand=raw[motion]*.57+raw[3]
            result=couple(demand)
            self.assertAlmostEqual(result[3],.43)
            self.assertAlmostEqual(demand[3],1.)
        batch=controls()
        self.assertEqual(batch.shape,(18,13))
        np.testing.assert_allclose(batch,couple(batch))
        for bad in [raw[0]*2.,-raw[0],np.full(13,np.nan),raw[0,:9]]:
            with self.assertRaises(ValueError):couple(bad)

    def test_cheek_support(self):
        q=np.zeros((7804,3))
        q[:4]=[[34.,30.,-18.],[-34.,30.,-18.],[34.,30.,-18.],[35.,65.,-18.]]
        skin=np.ones(len(q),bool)
        skin[2]=False
        d=np.zeros_like(q)
        np.testing.assert_array_equal(cheek_field(q,d,skin,config_for('f1')),0.)
        d[7803]=[1.85,4.17,-5.11]
        self.assertGreater(activation(q,d,1),.5)
        a=cheek_field(q,d,skin,config_for('f1'))
        self.assertGreater(np.linalg.norm(a[0]),.7)
        np.testing.assert_array_equal(a[1:4],0.)
        np.testing.assert_allclose(cheek_field(q,d*.5,skin,config_for('f1')),a*.5)

    def test_signed_key_and_midpoint(self):
        p=np.zeros((43000,3))
        for s in (-1,1):
            for rows,y in ((LOWER[s],-2.),(UPPER[s],3.)):
                p[rows,0]=s*np.linspace(18.,43.,len(rows))
                p[rows,1]=y
        p[468,1]=1.
        m=np.zeros((2,*p.shape))
        m[0,493,1]=2.
        m[1,UPPER[-1],1]=.75
        m[1,UPPER[1],1]=-.5
        time=np.array([0.,.3,.39])
        times=np.sort(np.r_[time,(time[1:]+time[:-1])*.5])
        rows=margins(p,m,times,time,np.array([[-.5,1.],[0.,0.],[1.,-1.]]))
        np.testing.assert_allclose([r['lip_mm'] for r in rows],[2.,1.5,1.,0.,-1.],atol=1.e-14)
        np.testing.assert_allclose([r['lid_mm'] for r in rows],
                                   [[5.75,4.5],[5.375,4.75],[5.,5.],[4.625,5.25],[4.25,5.5]])

    def test_rigid_fit_detects_nonrigid_residual(self):
        a=np.random.default_rng(41).normal(size=(32,3))
        b=a@np.array([[0.,1.,0.],[-1.,0.,0.],[0.,0.,1.]])+[4.,-8.,18.]
        self.assertLess(rigid_rms(a,b),1.e-10)
        self.assertGreater(rigid_rms(a,1.1*b),.09)
        self.assertGreater(rigid_rms(a,b*[-1.,1.,1.]),1.)

    def test_depth_correction_in_curve_span(self):
        curves=grid(np.array([[1.,-.5],[1.,.5],[1.,0.]]))
        np.testing.assert_array_equal(curves[:,1],[-.5,0.,.5,.25,0.])
        arch=np.zeros((len(curves),2,3))
        arch[:,1,0]=6.
        skin=arch+[0.,0.,.2]
        step,info=clearance(arch,skin,curves)
        self.assertGreater(float((curves@step).min()),.8)
        self.assertGreater(info['min_vertex_mm'][-1],1.)
        step,info=clearance(arch,skin+[0.,0.,2.],curves)
        np.testing.assert_array_equal(step,0.)
        with self.assertRaises(ValueError):
            clearance(arch,skin,np.zeros_like(curves))
        with self.assertRaises(ValueError):
            clearance(arch[:-1],skin,curves)
        with self.assertRaises(ValueError):
            grid(np.full((1,2),np.nan))

    def test_local_projection_is_independent_and_non_destructive(self):
        random=np.random.default_rng(456)
        modes=random.normal(size=(6,48,3))
        original=modes.copy()
        points=random.normal(size=(48,3))
        groups=[np.arange(i,i+8) for i in (0,8,16,24)]
        projected=translation_modes(modes,groups)
        np.testing.assert_array_equal(modes,original)
        np.testing.assert_array_equal(projected[:,32:],original[:,32:])
        np.testing.assert_allclose(translation_modes(projected,groups),projected,atol=1.e-14)
        for coeff in random.uniform(-1.,1.,(5,6)):
            posed=points+np.einsum('t,tvc->vc',coeff,projected)
            for ids in groups:
                np.testing.assert_allclose(pdist(posed[ids]),pdist(points[ids]))
                np.testing.assert_allclose(projected[:,ids[0]],modes[:,ids].mean(1))
        with self.assertRaises(ValueError):translation_modes(modes,groups+[groups[0]])
        with self.assertRaises(ValueError):translation_modes(modes,[np.array([-1])])

"""Synthetic V15.10 driver and probe tests without scans or GPU captures."""
import unittest
import numpy as np
from scipy.spatial.distance import pdist

from face_v1510_tissue import Driver,Eye,gaze,pair,orient,polar
from face_v1510_tissue_track import brief
from face_v1510_tissue_optics import choose
from face_v1510_tissue_repair import corner_gain,inbetweens,retreat


class TissueTests(unittest.TestCase):
    def test_absolute_yaw_and_pitch(self):
        shell=np.random.default_rng(17).normal(size=(124,3))
        for ray in ((0.,0.),(11.,-7.),(-13.,7.),(6.,11.)):
            matrix=orient(*ray)
            self.assertAlmostEqual(np.linalg.det(matrix),1.)
            np.testing.assert_allclose(pdist(shell),pdist(shell@matrix))
            np.testing.assert_allclose(polar(np.array([0.,0.,14.])@matrix),ray)

    def test_sides(self):
        np.testing.assert_array_equal(pair(.32),[.32,.32])
        np.testing.assert_array_equal(gaze([2.,5.]),[[2.,5.],[2.,5.]])
        np.testing.assert_array_equal(gaze([[-1.,4.],[1.,4.]]),[[-1.,4.],[1.,4.]])
        for values in ([2.], [1.,np.nan], [2.,3.,-1.]):
            with self.assertRaises(ValueError):gaze(values)
            with self.assertRaises(ValueError):pair(values)

    def test_aperture_in_translated_socket(self):
        eye=Eye.__new__(Eye)
        eye.split=3
        q=np.array([[-3.,2.,1.],[0.,4.,1.],[3.,2.,1.],[-3.,-.4,1.],[3.,-.8,1.]])
        for side in (-1,1):
            eye.side=side
            for c in (np.array([0.,0.,0.]),np.array([31.,39.,-41.])):
                points=q*[side,1.,1.]+c
                self.assertAlmostEqual(eye.gap(points,c),4.6)

    def template(self):
        d=Driver.__new__(Driver)
        q=np.zeros((7810,3))
        d.mouth=np.array([468,493,435,7803])
        d.envelope=np.ones(4)
        d.region=d.mouth
        d.teeth=np.array([7804,7805,7806,7807])
        d.upper,d.lower=np.split(d.teeth,2)
        q[d.mouth]=[[0,2,0],[0,-2,0],[-23,1,0],[23,1,0]]
        q[d.teeth]=[[0,2,-3],[1,2,-3],[0,-3,-4],[1,-3,-4]]
        d.closed=q.copy()
        d.closed[[468,493],1]=[.10,-.10]
        d.seam=.20
        d.p=q.copy()
        d.jaw=np.zeros((4,3));d.jaw[:2,1]=[.2,-.8]
        d.lower_rate=np.array([0.,-.55,-.1])
        d.eyes=[]
        return d,q

    def test_target_gaps_and_width(self):
        d,q=self.template()
        for target in [0.,1.5,4.,8.]:
            dst,r=d.drive(q,lip_mm=target,width_mm=50.,teeth_mm=.8)
            self.assertAlmostEqual(r['lip_mm'],max(.2,target))
            self.assertAlmostEqual(r['width_mm'],50.)
            for ids in (d.upper,d.lower):
                np.testing.assert_allclose(pdist(q[ids]),pdist(dst[ids]))
            np.testing.assert_array_equal(q,d.p)
            self.assertAlmostEqual(dst[d.upper[0],1],1.2)

    def test_enamel_avoidance_and_input_validation(self):
        d,q=self.template()
        q[d.upper,2]=-.3
        dst,report=d.drive(q,lip_mm=4.)
        self.assertGreater(report['setback_mm'],.5)
        self.assertGreater(report['clearance_bound_mm'],.95)
        np.testing.assert_allclose(pdist(q[d.teeth]),pdist(dst[d.teeth]))
        with self.assertRaises(ValueError):d.drive(q,lip_mm=np.inf)
        with self.assertRaises(ValueError):d.drive(q[:-1])

    def test_temporal_probe_and_loop_boundary(self):
        d=Driver.__new__(Driver)
        d.measure=lambda q:dict(lid_mm=q)
        t=np.array([0.,.031,.14])
        x=choose(d,[[6.,6.],[1.,2.],[.04,.03]],t)
        self.assertEqual(x['narrow']['index'],2)
        self.assertEqual(x['wide']['index'],0)
        self.assertLess(x['narrow']['capture_s'],t[-1])
        self.assertGreater(x['narrow']['capture_s'],t[-2])

    def test_midpoint_inversion_monitor(self):
        p=np.eye(3)
        f=np.array([[0,1,2]])
        t=np.array([0.,1.])
        motion=np.stack([p*0.,p[[1,0,2]]-p])
        rows=brief((p,motion,f,(t,np.eye(2))),'oral',np.zeros(3,int),[0.,.5,1.])['poses']
        self.assertEqual(rows[0]['degenerate'],0)
        self.assertEqual(rows[1]['degenerate'],1)
        self.assertEqual(rows[2]['flips']['skin'],1)

    def test_tongue_midpoint_and_velocity(self):
        enamel=np.zeros((2,1,3))
        tongue=np.array([[[-1.8,0.,-.1]],[[1.8,0.,-.1]]])
        depth,before,after=retreat(enamel,tongue)
        self.assertAlmostEqual(before,.1)
        self.assertGreaterEqual(after,1.1)
        moved=tongue-[0.,0.,depth]
        np.testing.assert_allclose(np.diff(inbetweens(moved),axis=0),np.diff(inbetweens(tongue),axis=0))
        self.assertEqual(retreat(enamel,moved)[0],0.)

    def test_temporal_lid_support(self):
        self.assertEqual(corner_gain(11.,.04,1.6),.04)
        self.assertEqual(corner_gain(10.,.04,1.6),0.)
        self.assertEqual(corner_gain(11.,.9,1.6),0.)
        self.assertEqual(corner_gain(11.,.04,-1.6),0.)
        self.assertTrue(0.<corner_gain(10.53,.37,1.24)<.04)

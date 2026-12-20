"""Synchronization, projection and control separation checks for the Multiface experiment."""
from copy import deepcopy
import unittest

import numpy as np

from face_v158_paired import CAMS, SPEC, fit, project, unpack, world, parse_krt
from mv_measure import read_json


class PairedStudy(unittest.TestCase):
    def test_expression_and_time_key(self):
        plan=read_json(SPEC)
        for tag in plan['records']:
            self.assertEqual(len(unpack(plan,tag)['photos']),3)
        for member in ('surface','photos'):
            data=deepcopy(plan)
            row=data['records']['E009']
            target=row[member] if member=='surface' else row[member][CAMS[1]]
            target['member']=target['member'].replace(row['frame'],'000001')
            with self.assertRaises(ValueError):unpack(data,'E009')
        plan['records']['E004']['photos'].pop(CAMS[0])
        with self.assertRaises(ValueError):unpack(plan,'E004')

    def test_pinhole(self):
        sample=b'000001\n7000 0 660\n0 7002 940\n0 0 1\n0 0 0 0 0\n1 0 0 -3\n0 1 0 5\n0 0 1 7\n'
        cam=parse_krt(sample)['000001']
        p=np.array([[9.,12.,1000.],[-22.,10.,970.]])
        uv,_=project(cam,p)
        x=world(cam,p)
        projected=np.array([660.,940.])+np.column_stack([-x[:,0],x[:,1]])/x[:,2:]*7002.
        np.testing.assert_allclose(uv,projected,atol=1.e-8)
        with self.assertRaises(ValueError):parse_krt(sample.replace(b'0 0 0 0 0',b'0.1 0 0 0 0'))

    def test_rigid_anchor(self):
        p=np.array([[0.,0.,0.],[1.,0.,0.],[0.,1.,0.],[1.,1.,0.]])
        tri=np.array([[0,1,2],[1,2,3]])
        q=p+[3.,-5.,1.]
        q[-1,2]+=.25
        old,driven=fit(p,tri,np.array([3]),q[3:],(np.arange(3),q[:3]))
        np.testing.assert_allclose(old,p+[3.,-5.,1.],atol=1.e-8)
        self.assertLess(abs(driven[-1,2]-q[-1,2]),.01)

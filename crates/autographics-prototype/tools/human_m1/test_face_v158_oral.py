"""Synthetic invariants for the registered V15.8 oral controls."""
import unittest
import numpy as np

from face_v158_oral import config_for,dental_parts,teeth,labial_shape,labial_motion
from face_v158_oral_review import visible


class OralTests(unittest.TestCase):
    def test_controls(self):
        for k in ('f1','m1'):
            for kind in ('geometry','color'):
                cfg=config_for(k,kind,None)
                self.assertEqual(config_for(k,kind,cfg),cfg)
                key=next(iter(cfg))
                for bad in (-.01,1.1,np.inf,float('nan'),True):
                    with self.assertRaises(ValueError):
                        config_for(k,kind,{**cfg,key:bad})
                with self.assertRaises(ValueError):
                    config_for(k,kind,dict(cfg,unexpected=.1))
        with self.assertRaises(ValueError): config_for('new','color',None)

    def test_frozen_profile(self):
        p=np.zeros((521,3))
        p[520]=[0.,-35.,1.]
        p[:4]=[[0.,-35.,4.],[-5.,-32.,4.],[-5.,-32.,4.],[3.,-30.,2.]]
        skin=np.ones(len(p),bool)
        skin[3]=False
        cfg=config_for('f1','geometry',None)
        np.testing.assert_array_equal(labial_shape(p,skin,dict(cfg,lip=0.)),0.)
        shift=labial_shape(p,skin,cfg)
        np.testing.assert_array_equal(shift[1],shift[2])
        np.testing.assert_array_equal(shift[3],0.)
        self.assertGreater(np.linalg.norm(shift[1]),.05)
        moves=np.zeros((2,len(p),3))
        for i,name in enumerate(('opening','smile')):
            q=labial_motion(p,moves,skin,dict(cfg,**{name:0.}),i)
            np.testing.assert_array_equal(q,0.)
            q=labial_motion(p,moves,skin,cfg,i)
            np.testing.assert_array_equal(q[3],0.)
            np.testing.assert_array_equal(q[1],q[2])

    def test_incisor_proportions(self):
        p=[]
        parts=[]
        for y in (0.,-11.):
            for j in range(6):
                x=(j-3.)*6.4
                parts.append(np.arange(len(p),len(p)+4))
                p.extend([[x+.05,y,0.],[x+6.35,y,0.],[x+.05,y+10.,0.],[x+6.35,y+10.,0.]])
        p=np.array(p)
        cfg=config_for('m1','geometry',None)
        d,widths=teeth(p,parts,cfg)
        self.assertGreater(widths[2][1],widths[1][1])
        self.assertGreater(widths[3][1],widths[4][1])
        self.assertLess(np.linalg.norm(d,axis=1).max(),2.)
        for i in [0,1,2,3,4,6,7,8,9,10]:
            q=p+d
            self.assertLess(q[parts[i],0].max(),q[parts[i+1],0].min())
        np.testing.assert_array_equal(teeth(p,parts,dict(cfg,arch=0.))[0],0.)

    def test_missing_teeth(self):
        with self.assertRaises(ValueError):
            dental_parts(np.zeros((3,3)),np.array([[0,1,2]]),np.zeros((3,2)))

    def test_occluded_enamel(self):
        x=np.array([[-.49,-36.49,0.],[.49,-36.49,0.],[.49,-35.51,0.],[-.49,-35.51,0.]])
        triangles=np.array([[0,1,2],[2,3,0]])
        f=np.vstack([triangles,triangles+4])
        tooth=np.arange(8)<4
        self.assertEqual(visible(np.vstack([x,x+[0.,0.,1.]]),f,tooth),0.)
        self.assertEqual(visible(np.vstack([x,x-[0.,0.,1.]]),f,tooth),1.)

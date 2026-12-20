import unittest
from hashlib import sha256

import numpy as np

from face_v9_field import (CONFIG,POINTS,design,controls,sample,partition,fit,warp)
from face_v9_inputs import mapped,split
from face_v9_model import check_recipe
from face_v9_measure import depth_scores
from mv_measure import read_json,digest


class FieldTests(unittest.TestCase):
    def setUp(self):
        self.c=read_json(CONFIG)
        self.eyes=np.array([[-30.,31.,-42.],[30.,31.,-42.]])

    def test_spline_and_evaluator_match(self):
        rng=np.random.default_rng(41)
        for name,dim in [('xy',2),('z',1)]:
            c=self.c['grid'][name]
            w=2*c['half']+1
            data=rng.normal(size=(w,w,dim))
            p=rng.uniform(-72.,72.,size=(200,2))
            a=design(p,c)
            np.testing.assert_allclose(a@data.reshape(-1,dim),sample(p,data,c['pitch_mm']),atol=1e-10)
            np.testing.assert_allclose(a.sum(1),1.)
            self.assertGreaterEqual(a.data.min(),0.)
            with self.assertRaises(ValueError):
                design(np.array([[1.e4,0.]]),c)

    def test_rigid_orbit_and_fixed_body(self):
        rng=np.random.default_rng(647)
        d=rng.normal(size=(45,3))
        q=self.eyes[0]+14.*d/np.linalg.norm(d,axis=1)[:,None]
        q=np.vstack([q,[0.,-180.,13.],[0.,12.,-188.],[96.,-8.,33.]])
        xy=rng.normal(size=(15,15,2))
        z=rng.normal(size=(27,27,1))
        v=warp(q,self.eyes,xy,z,self.c)
        drift=v-q
        np.testing.assert_allclose(drift[:-3]-drift[0],0.,atol=1e-12)
        np.testing.assert_array_equal(v[-3:],q[-3:])

    def test_camera_exclusion(self):
        for bad in ([],['a','a','c'],['a','b','c','d']):
            with self.assertRaises(ValueError):
                split(dict(fit_cameras=bad,test_cameras=['d']))
        self.assertEqual(split(dict(fit_cameras=list('abc'),test_cameras=['e'])),list('abc'))

    def test_registration_roundtrip(self):
        rec=dict(rotation_rad=[.13,-.04,.01],translation_mm=[1.,2.,-3.])
        p=np.array([[-50.,-18.,-17.],[14.,46.,-3.]])
        np.testing.assert_allclose(mapped(rec,mapped(rec,p),True),p,atol=1e-10)

    def test_withheld_scan_values_cannot_change_field(self):
        # A 2 mm parallel displacement on a flat face with a fixed registration.
        q=np.array([[-85.,-80.,-20.],[85.,-80.,-20.],[85.,80.,-20.],[-85.,80.,-20.]])
        f=np.array([[0,1,2],[2,3,0]])
        x,y=np.meshgrid(np.arange(-100,101),np.arange(-100,101))
        grid=np.dstack([x,y,np.full_like(x,-18)]).astype(float)
        landmarks={k:dict(source=[0.,0.,0.],point=[0.,0.,0.],median_px=2.) for k in POINTS}
        hold=partition(x,y,self.c['scan_split'])
        a=fit(q,f,self.eyes,landmarks,grid,self.c)
        grid[hold,2]=66.
        b=fit(q,f,self.eyes,landmarks,grid,self.c)
        self.assertEqual(a,b)
        xy,z=controls(a,self.c)
        self.assertAlmostEqual(float(sample(np.array([[0.,0.]]),z,8)[0,0]),2.,delta=.1)
        for bad in [True,999999,float('nan'),1.3]:
            a['xy'][0][0][0]=bad
            with self.assertRaises(ValueError):
                controls(a,self.c)

    def test_config_and_base_binding(self):
        base=b'base'
        pose,key=next(iter(self.c['cases'].items()))
        record=dict(actor=key,pose=pose,translation_mm=[0.]*3,rotation_rad=[0.]*3,
                    version=9,base_sha256=sha256(base).hexdigest(),config_sha256=digest(CONFIG))
        check_recipe(record,base)
        with self.assertRaises(ValueError):
            check_recipe(record,base+b'!')
        for extra in [dict(actor='new'),dict(config_sha256='wrong'),dict(rotation_rad=[float('inf')]*3)]:
            with self.assertRaises(ValueError):
                check_recipe(dict(record,**extra),base)

    def test_depth_requires_coverage(self):
        x,y=np.meshgrid(np.arange(-100,101),np.arange(-100,101))
        g=np.dstack([x,y,x*0.])
        mask=partition(x,y,self.c['scan_split'])
        r=depth_scores(dict(scan=g,v8=g+1.,v9=g),mask)
        self.assertEqual(r['total']['holdout']['v8']['mean'],1.)
        self.assertEqual(r['total']['holdout']['v9']['mean'],0.)
        bad=g.copy()
        bad[mask,2]=np.nan
        with self.assertRaises(ValueError):
            depth_scores(dict(scan=g,v8=g,v9=bad),mask)


if __name__=='__main__':
    unittest.main()

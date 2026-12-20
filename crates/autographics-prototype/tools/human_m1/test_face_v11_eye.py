"""AGE V11 ocular controls and closure checks on synthetic geometry."""
import unittest
import numpy as np
from face_v11_eye import CONFIG,adjust_lashes,check,lid,socket
from face_v8_eyes import UPPER,LOWER,curve
from mv_measure import read_json


class EyeTests(unittest.TestCase):
    def test_controls(self):
        for actor in ('f1','m1'):
            cfg=read_json(CONFIG)[actor]
            check(cfg)
            for bad in (-1.,True,float('nan'),3.,'2.0'):
                with self.assertRaises(ValueError):
                    check(dict(cfg,pupil_mm=bad))
            with self.assertRaises(ValueError):
                check(dict(cfg,unexpected=1.))
            del cfg['crease_mm']
            with self.assertRaises(ValueError):
                check(cfg)

    def test_posterior_fit(self):
        phi=np.arange(128)*2.399963
        y=np.linspace(-.99,.99,len(phi))
        w=np.sqrt(1.-y*y)
        q=np.c_[w*np.cos(phi),y,w*np.sin(phi)]*13.4
        q[q[:,2]>11.,2]+=.63
        center=np.array([31.,38.,-22.])
        c,r=socket(q+center)
        np.testing.assert_allclose(c,center,atol=1.e-8)
        self.assertAlmostEqual(r,13.4)
        q[q[:,2].argmin(),2]+=.01
        with self.assertRaises(ValueError):
            socket(q+center)
        with self.assertRaises(ValueError):
            socket(np.zeros((64,3)))

    def test_lids_open_and_blink(self):
        for side,actor in ((1,'f1'),(-1,'m1')):
            upper,lower=UPPER[side],LOWER[side]
            cfg=read_json(CONFIG)[actor]
            for gap in (8.,.1):
                p=np.zeros((max(upper+lower)+1,3))
                for guide,y in ((upper,gap*.5),(lower,-gap*.5)):
                    p[guide,0]=np.linspace(-11.,11.,len(guide))
                    p[guide,1]=y
                    p[guide,2]=14.
                p[:3]=[[23.,1.,14.],[0.,16.,14.],[0.,0.,1.]]
                ids=[0,1,2,*upper,*lower]
                delta=lid(p,ids,side,cfg)
                np.testing.assert_array_equal(delta[:3],np.zeros((3,3)))
                p[ids]+=delta
                xx=np.linspace(-7.,7.,57)
                separation=curve(p,upper,xx)[:,1]-curve(p,lower,xx)[:,1]
                self.assertGreater(separation.min(),gap*.85)
                self.assertLess(separation.max(),gap*1.15)

    def test_accessories(self):
        p=np.zeros((2042,3))
        for rows,sign in ((p[:1272],1.),(p[1272:1872],-1.)):
            strip=rows.reshape(-1,6,2,3)
            strip[:,:,:,1]=sign*np.linspace(0.,2.,6)[None,:,None]
            strip[:,:,:,0]=[-.05,.05]
        p[1872:,0]=np.repeat(np.linspace(-11.,11.,85),2)
        old=p.copy()
        rgb=np.ones_like(p)
        change=adjust_lashes(p,np.arange(len(p)),1,rgb)
        np.testing.assert_array_equal(p,old)
        new=p+change
        self.assertTrue(np.isfinite(new).all())
        self.assertTrue((rgb[:1872].max(1)<.06).all())
        self.assertTrue((rgb[1872:,0]>rgb[1872:,1]).all())
        self.assertTrue((new[:1872:2,0]<new[1:1872:2,0]).all())
        self.assertTrue((new[1872::2,1]<new[1873::2,1]).all())
        with self.assertRaises(ValueError):
            adjust_lashes(p,np.arange(len(p)-2),1,rgb)


if __name__=='__main__':
    unittest.main()

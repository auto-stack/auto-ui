"""V15.11 invariants for optics and registered strand/skin fields; no GLBs or GPU."""
import unittest
import numpy as np
from face_v1511_groom import complexion,cornea,settings,ribbon_field,tint
from face_v1511_groom_optics import CROWN,crown


class GroomTests(unittest.TestCase):
    def test_controls(self):
        for k in ('f1','m1'):
            for group in ('hair','skin'):
                cfg=settings(k,group)
                self.assertEqual(settings(k,group,cfg),cfg)
                for bad in ({},dict(cfg,actor=k),dict(cfg,**{min(cfg):True})):
                    with self.assertRaises(ValueError):
                        settings(k,group,bad)
        for group,control in [('skin',dict(seed=1.2)),('skin',dict(seed=2**32)),
                              ('hair',dict(flow=np.inf)),('hair',dict(root=np.nan)),
                              ('hair',dict(rough=.21)),('skin',dict(pupil=2.6))]:
            with self.assertRaises(ValueError):
                settings('f1',group,dict(settings('f1',group),**control))

    def test_connected_color(self):
        tris=np.array([[0,1,2],[2,1,3],[4,5,6]])
        size,grain=ribbon_field(tris,7,51)
        np.testing.assert_array_equal(size,[4]*4+[3]*3)
        np.testing.assert_array_equal(grain[:4],grain[0])
        np.testing.assert_array_equal(grain[4:],grain[-1])
        np.testing.assert_array_equal(grain,ribbon_field(tris[::-1,::-1],7,51)[1])
        self.assertNotEqual(grain[0],grain[-1])

    def test_optics(self):
        for k in ('f1','m1'):
            cfg=settings(k,'skin')
            tile=cornea(cfg,k)
            self.assertEqual(tile.shape,(72,72,4))
            self.assertEqual(tile.dtype,np.uint8)
            np.testing.assert_array_equal(tile,cornea(dict(cfg),k))
            changed=cornea(dict(cfg,wet=.18),k)
            np.testing.assert_array_equal(tile[...,[0,2,3]],changed[...,[0,2,3]])
            self.assertTrue((tile[...,1]!=changed[...,1]).any())

    def test_epidermis(self):
        xyz=np.zeros((32,30,3))
        xyz[:]=[37.,-8.,0.]
        xyz[0,:3]=[[31,20,0],[-31,20,0],[0,-30,4]]
        cfg=settings('m1','skin')
        base=complexion(xyz,20.,-30.,cfg)
        np.testing.assert_array_equal(base[0][0,:3],0.)
        self.assertTrue(np.isfinite(tint(xyz,20.,-30.,cfg)).all())
        a=complexion(xyz,20.,-30.,dict(cfg))
        b=complexion(xyz,20.,-30.,dict(cfg,seed=cfg['seed']+1))
        for i in (1,2):
            np.testing.assert_array_equal(base[i],a[i])
            self.assertGreater(np.std(base[i]-b[i]),.1)

    def test_crown(self):
        image=np.full((1024,1024,3),255,dtype='u1')
        l,t,r,b=CROWN
        image[t:b,l:r]=25
        image[t:b,l:(l+r)//2]=100
        measurements=crown(image)
        self.assertAlmostEqual(measurements['above80_pct'],50.)
        self.assertAlmostEqual(measurements['mean'],62.5)
        self.assertAlmostEqual(measurements['p99'],100.)

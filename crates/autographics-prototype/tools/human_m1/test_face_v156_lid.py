"""V15.6 optical-response, eyelid XYZ and immutable registration checks."""
import unittest

import numpy as np

from bake import WORK
from face_v11_skin import read_texture
from face_v156_eye import BOX, bake as optics
from face_v156_lid import (BLINK, CONFIG, TARGETS, apply, bake, channel, check,
                           closure, masks, parse, read_json, readback)


class Controls(unittest.TestCase):
    def test_controls(self):
        cfg=read_json(CONFIG)['f1']
        for delta in (dict(roll_mm=-.2),dict(taper=np.nan),dict(seal=True),
                      dict(tracking=2.),dict(crease=0.)):
            with self.assertRaises(ValueError):
                check(dict(cfg,**delta))

    def test_contact_shear(self):
        p=np.array([[12.7,.1,8.8],[12.7,.1,6.8],[18.,.1,7.],[0.,0.,15.]])
        delta=closure(p,.35)
        self.assertLess(delta[0],0.)
        self.assertGreater(delta[1],0.)
        self.assertEqual(delta[2],0.)
        self.assertAlmostEqual(delta[3],0.,places=11)
        np.testing.assert_array_equal(closure(p,0.),0.)

    def test_sphere_transport(self):
        p=np.array([[-3.,2.,12.],[5.,-4.,11.],[0.,2.,15.]])
        q=p.copy()
        apply(q,np.arange(2),(np.array([.2,-.1]),np.array([.8,-.35]),np.zeros(2)))
        np.testing.assert_allclose(np.linalg.norm(q,axis=1),np.linalg.norm(p,axis=1))
        np.testing.assert_allclose(q[:2,:2],[[-2.8,2.8],[4.9,-4.35]])
        np.testing.assert_array_equal(q[2],p[2])


@unittest.skipUnless((WORK/'face-v15-5-lab/actors/f1/bare/f1.glb').exists(),'Needs V15.5')
class RegisteredHeads(unittest.TestCase):
    def test_rebuild(self):
        for k in ('f1','m1'):
            with self.subTest(actor=k):
                original=(WORK/'face-v15-5-lab/actors'/k/'bare'/(k+'.glb')).read_bytes()
                result,stats=bake(original,k)
                self.assertGreater(stats['vertices'],1000)
                self.assertLess(stats['max_mm'],1.5)
                self.assertGreater(min(stats['max_xyz_mm']),.1)
                for side in stats['eyes'].values():
                    gap=side['after']['gap_mm']
                    self.assertLess(gap[2],side['before']['gap_mm'][2])
                    self.assertGreater(gap[1],7.)
                shaded,optical=optics(result,k)
                self.assertGreater(optical['changed'],100)
                d,x=parse(original)
                e,y=parse(result)
                g,z=parse(shaded)
                for key in ('meshes','nodes','animations','skins','textures','materials'):
                    self.assertEqual(d[key],e[key])
                    self.assertEqual(d[key],g[key])
                prim=d['meshes'][0]['primitives'][0]
                eyes,_=masks(channel(d,x,prim['attributes']['TEXCOORD_0']))
                changed={a[key] for a in [prim['attributes'],*prim['targets']]
                         for key in ('POSITION','NORMAL')}
                for i in range(len(d['accessors'])):
                    src,dst=channel(d,x,i),channel(e,y,i)
                    np.testing.assert_array_equal(dst,channel(g,z,i))
                    self.assertTrue(np.isfinite(dst).all())
                    if i in changed:
                        np.testing.assert_array_equal(src[eyes],dst[eyes])
                    else:
                        np.testing.assert_array_equal(src,dst)
                for i in range(len(d['images'])):
                    before,after=read_texture(e,y,i),read_texture(g,z,i)
                    np.testing.assert_array_equal(before,read_texture(d,x,i))
                    if i==0:
                        x0,y0,x1,y1=BOX
                        after[y0:y1,x0:x1]=before[y0:y1,x0:x1]
                    np.testing.assert_array_equal(before,after)
                p,m,_,_=readback(original,k,names=TARGETS)
                q,n,_,_=readback(result,k,names=TARGETS)
                delta=np.abs((q+n[BLINK])-(p+m[BLINK]))
                np.testing.assert_array_equal(q[p[:,1]<4.],p[p[:,1]<4.])
                if k=='m1':
                    self.assertLess(delta.max(),1.e-5)
                else:
                    self.assertLess(delta.max(),.65)
                    self.assertGreater(delta.max(),.07)


if __name__=='__main__':
    unittest.main()

"""Regression on the frozen V7 heads. No screenshots or paired scans required."""
import unittest
import numpy as np

from bake import WORK
from face_v6_views import pair, KEYS
from face_v8_base import Head
from face_v8_eyes import charts, eyes, extras, curve
from verify_nose import _crosses


class OrbitalTest(unittest.TestCase):
    @unittest.skipUnless((WORK/'face-v7-review/after/f1.glb').exists(), 'Need V7 review assets')
    def test_v7_registered_contact_and_driver(self):
        for key in KEYS:
            actor,folder=pair(WORK/'face-v7-review',key,True)
            with self.subTest(key=key):
                m=Head(folder/(key+'.glb'),actor)
                d,s,b,rgb,measure=eyes(m)
                globe=(m.moves[2]!=0.).any(1)
                for stream in (d,s,b):
                    self.assertFalse(stream[globe|(m.y<20.)].any())
                self.assertTrue(np.isfinite(rgb).all())
                self.assertTrue(np.array_equal(rgb[m.y<20.],m.rest_colors[m.y<20.]))
                for eye in measure.values():
                    self.assertLess(eye['max_gap_mm'],.35)
                    self.assertGreater(eye['min_gap_mm'],0.)
                    self.assertLess(eye['shell_drift_mm'],.0001)
                    self.assertLess(eye['smile_mm'],eye['neutral_mm'])
                v,tri,c,j,sm,g,bl=extras(m,d,s,b)
                self.assertEqual(c.shape,v.shape)
                self.assertFalse(g.any())
                self.assertEqual((int(tri.min()),int(tri.max())),(0,len(v)-1))
                for motion in (g,j,sm,bl):
                    a1,a2,a3=(v+motion)[tri].transpose(1,0,2)
                    self.assertGreater(np.linalg.norm(np.cross(a2-a1,a3-a1),axis=1).min(),1.e-6)
                for _,_,_,_,axes,p,u,l in charts(m):
                    mask=m.head&(abs(p[:,0])<18.)&(abs(p[:,1])<15.)&(p[:,2]>3.)
                    f=m.f[mask[m.f].any(1)]
                    x=np.linspace(-8.,8.,65)
                    gap=np.full_like(x,np.inf)
                    for t in (0.,.25,.5,.75,.95,1.):
                        q=p+(d+t*b)*axes
                        current=curve(q,u,x)[:,1]-curve(q,l,x)[:,1]
                        self.assertTrue(((current<gap)&(current>0.)).all())
                        gap=current
                        if key in ('f1','m1'):
                            self.assertEqual(len(_crosses(q[f])),0)
                    if key in ('f1','m1'):
                        self.assertEqual(len(_crosses((m.p+d+m.moves[1]+s)[f])),0)


if __name__=='__main__':
    unittest.main()

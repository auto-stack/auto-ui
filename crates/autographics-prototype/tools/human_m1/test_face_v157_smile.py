"""Regression tests for V15.7 AU12 transport and optional local model replay."""
from unittest import TestCase, skipUnless
import numpy as np

from face_v156 import folder
from face_v157_smile import BANK, PLAN, bake, check, influence, safety
from nose_v5_mesh import parse,channel


class SmileTransport(TestCase):
    def test_parameters(self):
        cfg=PLAN['f1']
        check(cfg)
        for bad in ({'velocity':True},{'sigma':np.nan},{'taper':.9},{'guide':-1},
                    {'depth':float('inf')},{'unknown':3}):
            with self.assertRaises(ValueError):
                check(dict(cfg,**bad))
        with self.assertRaises(ValueError):
            bake(b'', 'other')

    def test_protected(self):
        # Identical positions on either side of a UV seam receive the same field.
        q=np.array([[24.,-25.,-22.]]*3+[[0.,-25.,-22.],[24.,-25.,-41.],
                                        [24.,0.,-21.],[22.,-54.,-29.]])
        w=influence(q,np.array([True,True,False,True,True,True,True]))
        np.testing.assert_allclose(w,[1.,1.,0.,0.,0.,0.,0.])

    def test_fold_midway(self):
        # Area is positive at both ends yet negative at an interior extremum.
        p=np.array([[0.,0.,0.],[1.,0.,0.],[0.,1.,0.]])
        tri=np.array([[0,1,2]])
        report=safety(p,tri,p,p*[-2.,-.5,1.])
        self.assertEqual(report['flips'],0)
        self.assertAlmostEqual(report['min_ratio'],1.)
        self.assertAlmostEqual(report['min_projected'],-.125)
        with self.assertRaises(ValueError):
            safety(np.zeros_like(p),tri,p,p)

    @skipUnless(all((folder(k,'skin')/(k+'.glb')).exists() and
                    (BANK/k/(k+'.glb')).exists() for k in ('f1','m1')), 'No local V15.6 lab')
    def test_isolated_target(self):
        for k in ('f1','m1'):
            with self.subTest(actor=k):
                src=(folder(k,'skin')/(k+'.glb')).read_bytes()
                dst,stats=bake(src,k,PLAN[k])
                self.assertGreater(stats['min_projected'],0.)
                self.assertLess(stats['anchor_mm'][1],stats['anchor_mm'][0])
                old,x=parse(src)
                new,y=parse(dst)
                self.assertEqual(old['meshes'],new['meshes'])
                self.assertEqual(old['animations'],new['animations'])
                changed={i for i in range(len(old['accessors'])) if
                         not np.array_equal(channel(old,x,i),channel(new,y,i))}
                self.assertEqual(changed,set(old['meshes'][0]['primitives'][0]['targets'][1].values()))

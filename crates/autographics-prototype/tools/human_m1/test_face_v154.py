"""Regression guards for V15.4. No external scan or renderer needed."""
import unittest

import numpy as np

from face_v154_skin import SPEC, fields, check
from face_v154_metrics import sample
from face_v154_portrait import SPEC as CLIP, signals
from face_v154_review import decision
from face_v154_finish import darken
from face_v153_stability import tile_changes
from mv_measure import read_json


class Portrait(unittest.TestCase):
    def test_controls(self):
        setup = read_json(SPEC)['f1']
        for key, value in (('seed', False), ('film', 2.), ('melanin', -1.), ('capillary', np.nan)):
            with self.assertRaises(ValueError):
                check(dict(setup, **{key:value}))

    def test_pigment_mask_and_seed(self):
        cfg = read_json(SPEC)['m1']
        p = np.zeros((48,48,3))
        p[:,:,0] = 34.
        p[0,:,1] = 36.
        mask = np.ones(p.shape[:2])
        mask[8] = 0.
        def shade(recipe):
            return fields(p,mask,(32.,36.,19.,-10.,-35.),recipe)
        first = shade(cfg)
        self.assertFalse(first[0][[0,8]].any())
        self.assertGreater(first[0].sum(),1000.)
        for a,b in zip(first,shade(cfg)):
            np.testing.assert_array_equal(a,b)
        self.assertFalse(np.array_equal(first[1],shade(dict(cfg,seed=9))[1]))

    def test_fibre_lanes(self):
        a = np.full((2048,2048,4),160,dtype='u1')
        o = np.full((1024,1024,4),210,dtype='u1')
        b,p = a.copy(),o.copy()
        darken(b,p)
        self.assertGreater(tile_changes(a,b,2),0)
        self.assertGreater(tile_changes(o,p,0),0)
        np.testing.assert_array_equal(p[:,:,2:],o[:,:,2:])
        np.testing.assert_array_equal(b[:,:,3],a[:,:,3])

    def test_pose(self):
        times = np.array([0.,1.2,2.4,4.2,7.39,11.3])
        for k in ('f1','m1'):
            w = signals(times,CLIP['pose'][k])
            self.assertEqual(w.shape,(6,13))
            self.assertFalse(w[[0,-1]].any())
            self.assertEqual(w[2,3],1.)
            self.assertFalse(w[2,[2,4]].any())
            self.assertTrue((w>=0).all() and (w<=1).all())
            self.assertGreater(w[3,2],w[1,2])
        with self.assertRaises(ValueError):
            signals(times[::-1],CLIP['pose']['f1'])

    def test_flat_field(self):
        for turn in (False,True):
            values = sample(np.full((512,512,3),96.),(256,256),124,turn)
            for region in values.values():
                self.assertAlmostEqual(region['mean'],96.)
                self.assertAlmostEqual(region['detail'],0.)

    def test_fail_closed(self):
        with self.assertRaises(ValueError):
            decision(dict(passed=False))
        row = dict(delta=.001, max_delta=.005, passed=True)
        panel = dict(subjects=list(range(16)),errors={str(i):dict(f1=row,m1=row) for i in range(10)})
        gate = dict(passed=True,failures=[],mean_limit=.01,individual_limit=.05,
                    groups={name:panel for name in ('ast12','ast13','hutubs')})
        self.assertEqual(decision(gate)['ast12']['m1']['worse'],10)
        row['max_delta'] = .06
        with self.assertRaises(ValueError):
            decision(gate)


if __name__=='__main__':
    unittest.main()

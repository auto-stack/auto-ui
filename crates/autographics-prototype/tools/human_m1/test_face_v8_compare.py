"""Whole portrait metrics use independent rulers and retain visible regressions."""
import unittest
from unittest.mock import patch

import numpy as np

from face_v8_compare import BANDS, GROUPS, action, bases, errors, profile


class WholeFaceTest(unittest.TestCase):
    def test_bases(self):
        self.assertEqual(bases(),dict(f1='f1',m1='m1',a='f1',b='m1',c='m1'))

    def test_group_errors_keep_sign_and_ruler(self):
        features = {k:0. for names in GROUPS.values() for k in names}
        ref = dict(features=features,yaw_deg=-23.)
        before = dict(features=dict(features,ipd=.04),yaw_deg=-35.)
        after = dict(features=dict(features,ipd=-.02,nose_width=-.01),yaw_deg=-34.)
        result = errors('left',ref,before,after)
        self.assertEqual(result['yaw_gap_deg'],[12.,11.])
        self.assertAlmostEqual(result['delta_pp'],-1/13)
        self.assertAlmostEqual(result['region_delta_pp']['nose'],.5)
        self.assertAlmostEqual(result['after']['signed_pp']['ipd'],-2.)

    def test_profile_bands(self):
        self.assertEqual([i for a,b in BANDS.values() for i in range(a,b+1)],list(range(20,98)))
        ref = dict(features={str(i):0. for i in range(20,98)},tip_fraction=.65)
        after = dict(features={**ref['features'],'90':.11},tip_fraction=.67)
        result = errors('profile',ref,ref,after)
        self.assertAlmostEqual(result['after']['regions_pp']['chin'],1.)
        self.assertAlmostEqual(result['delta_pp'],11/78)
        self.assertAlmostEqual(result['signed_tip_height_pp'][1],2.)

    def test_contour_translation_crop_and_direction(self):
        m = np.zeros((400,400),dtype=bool)
        for y in range(20,370):
            x = np.interp(y,[20,100,170,220,240,312,320,370],[173,110,118,90,110,120,175,184])
            m[y,int(x):333] = True
        a = profile(m)
        b = profile(np.roll(m,12,axis=1))
        np.testing.assert_allclose(list(a['features'].values()),list(b['features'].values()),atol=1e-12)
        self.assertEqual(a['height_px'],b['height_px'])
        for bad in [m[::-1],m[:,::-1],m[20:],m[:300],np.zeros_like(m)]:
            with self.assertRaises(ValueError):
                profile(bad)

    def test_lost_landmarks_are_not_zero_response(self):
        im = np.zeros((200,200,3),np.uint8)
        neutral = dict(width_px=100.,points=dict(eye_l=[70,70],eye_r=[130,70],mouth_center=[100,120]))
        changed = im.copy()
        changed[70,70] = 255
        with patch('face_v8_compare.observe',return_value=dict(ok=False,reason='missing')):
            result = action(im,changed,neutral)
            self.assertFalse(result['observed'])
            self.assertNotIn('delta_pp',result)
            self.assertFalse(result['identical_to_front'])
            self.assertGreater(result['windows']['eye_l']['mae_rgb'],0.)
            self.assertEqual(result['windows']['eye_r']['mae_rgb'],0.)


if __name__=='__main__':
    unittest.main()

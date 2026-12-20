"""Fixed-view illumination protocol checks. Local frozen frames are optional."""
import json
import unittest

import numpy as np

from bake import WORK
from face_v152_metrics import (PINS, boxes, distribution, eye_pixels, frame,
                               measure, transition)
from mv_measure import rgb


class Diagnostics(unittest.TestCase):
    def test_clip_counts_pixels_not_channels_or_luma(self):
        colors = np.array([[255, 0, 255], [249, 249, 249], [0, 251, 0], [0, 0, 0]])
        stats = distribution(colors @ [.2126, .7152, .0722], colors.max(1))
        self.assertEqual(stats['near_clip_pct'], 50.)
        self.assertEqual(stats['clip_pct'], 25.)

    def test_profiles_from_nose_outwards_and_from_lid_down(self):
        outward = np.tile(np.arange(21.), (12, 1))
        horizontal = transition([outward[:, ::-1], outward], True)
        vertical = transition([outward.T, outward.T], False)
        self.assertEqual(horizontal, vertical)
        self.assertEqual(horizontal['step_p95'], 5.)
        self.assertEqual(horizontal['side_delta'], [18., 18.])
        # The edge between windows is not an image gradient.
        flat = transition([outward*0, outward*0+80], True)
        self.assertEqual(flat['step_peak'], 0.)

    def test_contrast_and_detail_survive_profile_reduction(self):
        im = np.full((1024, 1024, 3), 120, dtype=np.uint8)
        rects = boxes('f1')
        flat = frame(im, rects, {})
        pattern = 25*((np.arange(128)//2) % 2)*2 - 25
        for x, y, u, v in rects['cheek']:
            im[y:v, x:u] = 120+pattern[:u-x, None]
        textured = frame(im, rects, {})
        for name in ['fine_sd', 'contrast_sd']:
            self.assertAlmostEqual(flat['cheek'][name], 0.)
            self.assertGreater(textured['cheek'][name], 5.)

    def test_fail_wrong_layout(self):
        with self.assertRaises(ValueError):
            frame(np.zeros((768, 1024, 3), np.uint8), boxes('m1'), {})
        with self.assertRaises(ValueError):
            measure(b'', 'm1', {'left': None, 'right': None, 'studio': None})
        with self.assertRaises(ValueError):
            boxes('unknown')


ROOT = WORK/'face-v14-lab/actors'


@unittest.skipUnless(all((ROOT/k/'bare'/file).exists() for k in PINS
                         for file in (k+'.glb', 'frames/front.png')),
                     'Local V14 front captures unavailable')
class Registered(unittest.TestCase):
    def test_bilateral_visibility(self):
        for k in PINS:
            with self.subTest(actor=k):
                folder = ROOT/k/'bare'
                blob = (folder/(k+'.glb')).read_bytes()
                image = rgb(folder/'frames/front.png')
                masks = eye_pixels(blob, k)
                selected = np.zeros(image.shape[:2], dtype=bool)
                for regions in masks.values():
                    self.assertEqual(len(regions), 2)
                    for side, pixels in enumerate(regions):
                        self.assertFalse(selected[pixels].any())
                        self.assertGreater(len(pixels[0]), 150)
                        self.assertTrue(np.all((pixels[1] > 512) == bool(side)))
                        selected[pixels] = True
                stats = frame(image, boxes(k), masks)
                self.assertGreater(stats['sclera']['median'], stats['iris']['median'])
                self.assertGreater(stats['iris']['p99'], stats['sclera']['median'])
                self.assertEqual(json.loads(json.dumps(stats, allow_nan=False)), stats)


if __name__ == '__main__':
    unittest.main()

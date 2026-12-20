"""Small paired-view tests. No real photos or renderer needed."""
from inspect import signature
from pathlib import Path
from tempfile import TemporaryDirectory
import unittest

from PIL import Image

from face_v15_appearance import AGE_SHA, capture, render_controls
from face_v152_paired import BOXES, STAGES, score, pixels


def row(scale):
    regions = {k: dict(mae=6.*scale if k == 'eye' else 0., bias=-scale, zncc=.1*scale,
                       samples=100 if k == 'eye' else 1) for k in BOXES}
    return dict(stages=dict.fromkeys(STAGES),
                appearance={s: regions for s in STAGES},
                detector={s: dict(ok=True, mean_pp=scale, iris_pp=2.*scale) for s in STAGES})


class Paired(unittest.TestCase):
    def test_weighting_and_missing_detections(self):
        first, second = row(1), row(3)
        second['detector']['v152'] = dict(ok=False)
        result = score([first, second])
        self.assertEqual(result['frames'], 2)
        self.assertEqual(result['paired_detections'], 1)
        for s in STAGES:
            self.assertEqual(result['detector'][s], dict(mean_pp=1., iris_pp=2.))
            self.assertEqual(result['means'][s]['mae'], 2.)
            self.assertEqual(result['regions'][s]['eye']['mae'], 12.)
            self.assertAlmostEqual(result['means'][s]['zncc'], .2)
            self.assertEqual(result['means'][s]['bias'], -2.)

    def test_no_common_detection_is_not_zero_error(self):
        r = row(1)
        r['detector']['v10'] = dict(ok=False)
        summary = score([r])
        self.assertEqual(summary['paired_detections'], 0)
        for s in STAGES:
            self.assertIsNone(summary['detector'][s]['mean_pp'])
            self.assertIsNone(summary['detector'][s]['iris_pp'])
        with self.assertRaises(ValueError):
            score([])

    def test_distinguishes_encoding_and_pixel_changes(self):
        with TemporaryDirectory() as d:
            a, b = Path(d)/'a.png', Path(d)/'b.png'
            img = Image.new('RGB', (8, 8), (120, 130, 140))
            img.save(a, compress_level=0)
            img.save(b, compress_level=9)
            self.assertTrue(pixels(a, a)['byte_equal'])
            self.assertFalse(pixels(a, b)['byte_equal'])
            self.assertEqual(pixels(a, b)['changed_pixels'], 0)
            img.putpixel((4, 2), (90, 130, 140))
            img.save(b)
            change = pixels(a, b)
            self.assertEqual(change['max_abs_rgb'], 30)
            self.assertEqual(change['changed_pixels'], 1)
            self.assertAlmostEqual(change['mean_abs_rgb'], 30./(3*64))

    def test_renderer_override_is_explicit(self):
        for fn in (render_controls, capture):
            p = signature(fn).parameters['renderer_sha']
            self.assertEqual(p.default, AGE_SHA)
            self.assertEqual(p.kind, p.KEYWORD_ONLY)
        with self.assertRaisesRegex(ValueError, 'Unregistered AGE'):
            capture(None, Path(__file__), None, None, None, None, None, None, False, False)


if __name__ == '__main__':
    unittest.main()

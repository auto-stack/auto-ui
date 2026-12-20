"""Static and animated eyelid constraints for the two V15.2 bases."""
import unittest
import numpy as np

from bake import WORK
from face_v13_eye_review import measure
from face_v153_lid import (CONFIG, EDIT, TARGETS, bake, channel, check, masks, parse, read_json)
from face_v153_lid_review import probe


class Controls(unittest.TestCase):
    def test_limits(self):
        for actor in ('f1', 'm1'):
            cfg = read_json(CONFIG)[actor]
            check(cfg)
            for wrong in (True, .51, -1., None, np.nan):
                with self.assertRaises(ValueError):
                    check(dict(cfg, roll=wrong))
            with self.assertRaises(ValueError):
                check(dict(cfg, unknown=0))

    def test_wrong_actor(self):
        with self.assertRaises(ValueError):
            bake(b'', 'none')


@unittest.skipUnless((WORK/'face-v15-2-lab/actors/f1/final/f1.glb').exists(), 'Local V15.2 bases required')
class Registered(unittest.TestCase):
    def test_protected_streams_and_closure(self):
        for k in ('f1', 'm1'):
            with self.subTest(actor=k):
                original = (WORK/'face-v15-2-lab/actors'/k/'final'/(k+'.glb')).read_bytes()
                out, stats = bake(original, k)
                self.assertEqual(set(stats['targets']), set(EDIT))
                d, b = parse(original)
                doc, data = parse(out)
                p = d['meshes'][0]['primitives'][0]
                eye, _ = masks(channel(d, b, p['attributes']['TEXCOORD_0']))
                allowed = {idx for name, target in zip(TARGETS, p['targets'])
                           if name in EDIT for idx in target.values()}
                for index in range(len(d['accessors'])):
                    a, c = channel(d, b, index), channel(doc, data, index)
                    if index in allowed:
                        np.testing.assert_array_equal(a[eye], c[eye])
                        self.assertTrue(np.isfinite(c).all())
                    else:
                        np.testing.assert_array_equal(a, c)
                self.assertEqual(d['materials'], doc['materials'])
                self.assertEqual(d['animations'], doc['animations'])
                self.assertEqual(d['images'], doc['images'])
                probe_doc, probe_data = parse(probe(out))
                probe_doc['materials'][0]['extras']['age_cornea_v2'] = True
                self.assertEqual(probe_doc, doc)
                self.assertEqual(data, probe_data)
                settings = read_json(WORK/'face-v14-lab/actors'/k/'build.json')['eye']
                a, b = [measure(blob, k, settings) for blob in (original, out)]
                for key in ('open_y_mean_mm', 'shell_max_separation_mm', 'max_endpoint_error_mm'):
                    self.assertEqual(a[key], b[key])
                self.assertLess(b['gap_z_rms_mm'], a['gap_z_rms_mm'])
                self.assertGreater(b['tolerance_mm'][0], .01)
                self.assertLess(b['tolerance_mm'][1], a['tolerance_mm'][1])


if __name__ == '__main__':
    unittest.main()

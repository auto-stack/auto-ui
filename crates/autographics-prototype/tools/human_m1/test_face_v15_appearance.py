"""Synthetic controls. No study subjects or native renderer needed."""
from pathlib import Path
import unittest

import numpy as np

from face_v8_cal_preview import mesh
from face_v15_appearance import ACTORS, BOXES, clay, render_controls, response, summarize
from nose_portrait import encode
from nose_v5_mesh import channel, parse


class AppearanceTests(unittest.TestCase):
    def test_neutral_material_does_not_touch_geometry(self):
        points = np.eye(3, dtype='<f4')
        doc, data = parse(mesh(points, points, np.array([[0, 1, 2]], dtype='<u4')))
        colors = np.full_like(points, .25)
        doc['meshes'][0]['primitives'][0]['attributes']['COLOR_0'] = 3
        doc['bufferViews'].append(dict(buffer=0, byteOffset=len(data), byteLength=colors.nbytes))
        doc['accessors'].append(dict(bufferView=3, componentType=5126, count=3, type='VEC3'))
        doc['materials'][0]['extras'] = dict(age_skin_scatter=True)
        blob = encode(doc, data+colors.tobytes())
        model, buf = parse(clay(blob))
        self.assertEqual(data, buf[:len(data)])
        np.testing.assert_array_equal(channel(model, buf, 3), np.ones_like(colors))
        self.assertNotIn('extras', model['materials'][0])
        self.assertEqual(model['materials'][0]['pbrMetallicRoughness']['metallicFactor'], 0.)
        self.assertEqual(clay(blob), clay(clay(blob)))

    def test_sign_visibility_and_patch_contrast(self):
        reference = np.arange(20*20, dtype=float).reshape(20, 20) / 2 + 30.
        observed = reference - 10.
        valid = np.ones_like(reference, dtype=bool)
        valid[:2] = False
        observed[:2] = np.nan
        region = dict(eye=np.ones_like(valid))
        scores = response(reference, observed, valid, region)['eye']
        self.assertEqual(scores['samples'], 360)
        self.assertEqual(scores['mae'], 10.)
        self.assertEqual(scores['bias'], -10.)
        self.assertAlmostEqual(scores['zncc'], 1.)
        negative = response(reference, 255.-reference, valid, region)['eye']
        self.assertAlmostEqual(negative['zncc'], -1.)
        with self.assertRaises(ValueError):
            response(reference, observed, ~region['eye'], region)

    def test_equal_weight_per_region_and_camera(self):
        rows = []
        for i in range(2):
            metrics = {k: dict(mae=(i+1)*6 if k == 'eye' else 0, bias=-i, zncc=.5, samples=i+1)
                       for k in BOXES}
            rows.append(dict(stages=dict(bare={}), appearance=dict(bare=metrics)))
        self.assertEqual(summarize(rows)['bare'], dict(mae=1.5, bias=-.5, zncc=.5))

    def test_only_registered_subjects_and_local_stage_names(self):
        pose = next(iter(ACTORS))
        for key, stage in [('other', 'bare'), (pose, '../other'), (pose, r'..\other')]:
            with self.assertRaisesRegex(ValueError, 'Invalid pose or stage'):
                render_controls(Path('.'), Path('.'), key, {stage: b''}, Path('.'))


if __name__ == '__main__':
    unittest.main()

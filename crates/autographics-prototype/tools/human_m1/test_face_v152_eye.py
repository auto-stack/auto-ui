"""Unit tests for the V15.2 optical tile, including optional local GLB round trips."""
import unittest

import numpy as np

from bake import WORK
from face_v11_skin import read_texture
from face_v152_eye import CHART, CONFIG, LAYOUT, SIZE, bake, check_chart, encode, patch
from mv_measure import read_json
from nose_v5_mesh import channel, parse


class OpticalTile(unittest.TestCase):
    def test_forward_parameters(self):
        self.assertEqual(encode({key: x for key, (x, _) in LAYOUT.items()}), [0]*4)
        self.assertEqual(encode({key: x+d for key, (x, d) in LAYOUT.items()}), [255]*4)
        cfg = read_json(CONFIG)['f1']
        codes = encode(cfg)
        self.assertEqual(encode(dict(reversed(list(cfg.items())))), codes)
        for key, value in zip(('iris_gain', 'cornea_roughness', 'shadow_relief', 'sclera_gain'), codes):
            x, d = LAYOUT[key]
            self.assertLessEqual(abs(cfg[key]-x-d*value/255.), d/510.)

    def test_unphysical_configuration(self):
        cfg = read_json(CONFIG)['m1']
        for bad in (False, -1., np.nan, np.inf, '2.0', 3.6):
            with self.assertRaises(ValueError):
                encode(dict(cfg, iris_gain=bad))
        for bad in ([], {}, dict(cfg, gain=2)):
            with self.assertRaises(ValueError):
                encode(bad)

    def test_constant_tile_only(self):
        orm = np.empty((SIZE, SIZE, 4), 'u1')
        orm[:] = [255, 255, 0, 0]
        before = orm.copy()
        code = encode(read_json(CONFIG)['f1'])
        box = patch(orm, code)
        changed = np.any(orm != before, axis=2)
        self.assertEqual(box, [5, 10, 77, 82])
        self.assertEqual(int(changed.sum()), 72*72)
        self.assertTrue((orm[changed] == code).all())
        with self.assertRaises(ValueError):
            patch(orm, code)

    def test_no_aliasing(self):
        uv = np.vstack([np.broadcast_to(CHART, (7168, 2)), [[.3, .4], [.4, .4], [.5, .5]]])
        tri = np.array([[0, 1, 2], [7168, 7169, 7170]])
        check_chart(uv, tri)
        with self.assertRaises(ValueError):
            check_chart(uv, np.array([[0, 7168, 7169]]))
        uv[-3:] = [[0., 0.], [.5, .04], [.04, .5]]
        with self.assertRaises(ValueError):
            check_chart(uv, tri)


@unittest.skipUnless((WORK/'face-v14-lab/actors/f1/bare/f1.glb').exists(),
                     'Requires the V14 local subjects')
class RegisteredOptics(unittest.TestCase):
    def assert_isolated(self, blob, k):
        out, stats = bake(blob, k)
        source, buf = parse(blob)
        doc, data = parse(out)
        self.assertIs(doc['materials'][0]['extras'].pop('age_cornea_v2'), True)
        for key in ('materials', 'meshes', 'nodes', 'animations', 'skins', 'textures', 'accessors'):
            self.assertEqual(doc.get(key), source.get(key))
        for idx in range(len(doc['accessors'])):
            np.testing.assert_array_equal(channel(source, buf, idx), channel(doc, data, idx))
        for idx in (1, 2):
            a = doc['bufferViews'][doc['images'][idx]['bufferView']]
            b = source['bufferViews'][source['images'][idx]['bufferView']]
            self.assertEqual(data[a['byteOffset']:a['byteOffset']+a['byteLength']],
                             buf[b['byteOffset']:b['byteOffset']+b['byteLength']])
        mask = read_texture(source, buf, 0)
        mask[10:82, 5:77] = stats['rgba']
        np.testing.assert_array_equal(mask, read_texture(doc, data, 0))
        with self.assertRaises(ValueError):
            bake(out, k)

    def test_styled_and_bare(self):
        for k in ('f1', 'm1'):
            for mode in ('styled', 'bare'):
                with self.subTest(actor=k, mode=mode):
                    self.assert_isolated((WORK/'face-v14-lab/actors'/k/mode/(k+'.glb')).read_bytes(), k)

    @unittest.skipUnless((WORK/'face-v15-lab/cameras.json').exists(), 'Requires local V15.1 controls')
    def test_static_gaze(self):
        from face_v15 import PLAN
        from face_v15_capture import reconstruct
        for pose, case in PLAN['cases'].items():
            with self.subTest(actor=pose):
                k = case['actor']
                lab = WORK/'face-v15-lab'/pose
                original = (WORK/'face-v14-lab/actors'/k/'bare'/(k+'.glb')).read_bytes()
                blob = reconstruct(original, read_json(lab/'identity.at'), read_json(lab/'look.at'))
                self.assert_isolated(blob, k)


def glints(work=WORK):
    """Opt-in four-frame probe on the synthetic subjects, using the same weak sun."""
    from bake import atom, call
    from face_v9_surface_review import record
    from face_v10 import save
    from face_v152_metrics import LUMA
    from mv_measure import digest, rgb
    from verify import require

    lab = work/'face-v15-2-lab'
    exe = lab/'runtime/age-asset.exe'
    results = {}
    for k, (x1, y1) in [('f1', (397, 505)), ('m1', (394, 497))]:
        root = lab/'pilot-eye'/k
        src = work/'face-v14-lab/actors'/k/'bare'
        blob, _ = bake((src/(k+'.glb')).read_bytes(), k)
        record(root/(k+'.glb'), blob, True)
        record(root/'stage.age3d.at', (src/'stage.age3d.at').read_bytes(), True)
        cfg = read_json(src/'portrait.json')
        cfg['shots'] = [s for s in cfg['shots'] if s['name'] == 'front']
        lamp = cfg['environment']['lights'][0]
        keys = {}
        for tag, sign in [('key_l', -1.), ('key_r', 1.)]:
            cfg['environment']['lights'] = [dict(lamp, position=[1.6*sign, 2.45, 2.2], energy=18.)]
            scene = root/(tag+'.age3d.at')
            dst = root/tag
            if not scene.is_file():
                atom(exe, root, tag, cfg)
            require(cfg == read_json(root/(tag+'.json')), 'Invalid probe')
            if not (dst/'report.json').exists():
                call(exe, root, 'check', scene.name, dst, '--ssaa', 2)
            require(read_json(dst/'report.json')['passed'], 'Frame failed')
            out = dst/'front.png'
            y = rgb(out) @ LUMA
            peaks = []
            for xc in (x1, 1024-x1):
                xx, yy = np.meshgrid(np.arange(xc-17, xc+18), np.arange(y1-10, y1+11))
                mask = (xx-xc)**2 + (yy-y1)**2 <= 17**2
                patch = y[yy[mask], xx[mask]]
                i = np.argmax(patch)
                peaks.append(dict(x=int(xx[mask][i]), y=int(yy[mask][i]), luma=round(float(patch[i]), 3)))
            keys[tag] = dict(peak=peaks, frame=digest(out), scene=digest(scene))
        shift = [b['x'] - a['x'] for a, b in zip(keys['key_l']['peak'], keys['key_r']['peak'])]
        require(min(shift) > 0, 'Expected a light-dependent glint')
        results[k] = dict(horizontal_peak_shift_px=shift, keys=keys, centers=[[x1, y1], [1024-x1, y1]])
        print(k, shift)
    protocol = ('Peak Y prime inside 17px-radius frontal iris windows, restricted to +/-10px vertically. '
                'Only key x changes from -1.6 to 1.6m. Original weak sun, no other lamps.')
    save(lab/'pilot-eye/glints.json', dict(renderer=digest(exe), results=results, protocol=protocol), True)


if __name__ == '__main__':
    import sys
    if sys.argv[1:] == ['--glints']:
        glints()
    else:
        unittest.main()

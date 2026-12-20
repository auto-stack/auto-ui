"""Material-only and light-following checks on the V15.3 head."""
import sys
import unittest

import numpy as np

from bake import WORK
from face_v9_surface_review import record
from face_v10 import save
from face_v11_skin import read_texture
from face_v152_capture import run_view
from face_v152_runtime import seal
from face_v154_eye import CONFIG, BOX, bake, optical_tile
from mv_measure import digest, read_json, rgb
from nose_v5_mesh import parse, channel
from face_v154_glint import CENTERS, REFS, centroid
from verify import require


class Surface(unittest.TestCase):
    def test_bounded(self):
        cfg = read_json(CONFIG)['f1']
        for change in (dict(tear_roughness=.12), dict(tear_roughness=.18, edge_roughness=.17),
                       dict(sclera_gain=1.1), dict(iris_gain=np.inf), dict(seed=True),
                       dict(shadow_relief=-.1), dict(sclera_gain=2.7), dict(flash=1.)):
            with self.subTest(change=change), self.assertRaises(ValueError):
                optical_tile(dict(cfg, **change))

    def test_no_painted_highlight(self):
        for k in CENTERS:
            cfg = read_json(CONFIG)[k]
            a = optical_tile(cfg)
            b = optical_tile(dict(cfg, seed=cfg['seed']+1))
            self.assertEqual(a.shape, (72, 72, 4))
            self.assertEqual(a.dtype, np.uint8)
            self.assertTrue((np.ptp(a, axis=(0, 1)) > 0).all())
            np.testing.assert_array_equal(a, optical_tile(cfg))
            # The only directional variation is in pigment. The tear film,
            # sclera relief and limbal transition are independent of seed.
            np.testing.assert_array_equal(a[..., 1:], b[..., 1:])
            self.assertFalse(np.array_equal(a[..., 0], b[..., 0]))
            np.testing.assert_array_equal(a[:18, :, 0], b[:18, :, 0])

    def test_limbal_transition(self):
        tile = optical_tile(read_json(CONFIG)['m1'])
        self.assertLess(tile[36, 36, 1], tile[36, 49, 1])
        self.assertLess(tile[36, 46, 3], tile[36, 53, 3])
        self.assertLess(tile[36, 64, 3], tile[36, 53, 3])


@unittest.skipUnless((WORK/'face-v15-3-lab/final/f1/bare/f1.glb').exists(),
                     'Requires registered V15.3 GLBs')
class Registered(unittest.TestCase):
    def test_frames_and_materials_unchanged(self):
        for k in CENTERS:
            for mode in ('bare', 'styled'):
                with self.subTest(k=k, mode=mode):
                    file = WORK/'face-v15-3-lab/final'/k/mode/(k+'.glb')
                    blob = file.read_bytes()
                    out, stats = bake(blob, k)
                    self.assertEqual(stats['box'], list(BOX))
                    source, buf = parse(blob)
                    doc, data = parse(out)
                    for key in ('materials', 'meshes', 'nodes', 'animations', 'skins', 'textures',
                                'images', 'samplers', 'accessors'):
                        self.assertEqual(doc.get(key), source.get(key))
                    for i in range(len(source['accessors'])):
                        np.testing.assert_array_equal(channel(source, buf, i), channel(doc, data, i))
                    for i in (1, 2):
                        np.testing.assert_array_equal(read_texture(source, buf, i), read_texture(doc, data, i))
                    orm = read_texture(source, buf, 0)
                    orm[10:82, 5:77] = optical_tile(read_json(CONFIG)[k])
                    np.testing.assert_array_equal(orm, read_texture(doc, data, 0))
                    with self.assertRaises(ValueError):
                        bake(out, k)


def sample(image, k):
    # Fixed windows in the frozen V15.3 studio. The iris window includes
    # the pupil. Neither it nor the temporal/nasal patches are segmentations.
    y = image @ [.2126, .7152, .0722]
    x, cy = CENTERS[k]
    eyes = []
    for cx in (x, 1024-x):
        yy, xx = np.mgrid[cy-9:cy+10, cx-17:cx+18]
        inside = np.hypot(xx-cx, yy-cy) <= 17
        values = y[yy[inside], xx[inside]]
        whites = np.stack([y[cy-3:cy+4, cx-35:cx-28], y[cy-3:cy+4, cx+29:cx+36]])
        i = values.argmax()
        eyes.append(dict(center=[cx, cy], peak_xy=[int(xx[inside][i]), int(yy[inside][i])],
                         peak=float(values[i]), above150=int((values > 150.).sum()),
                         iris_median=float(np.median(values)), white_median=float(np.median(whites))))
    return eyes


def probe(work, write=False, replay=False):
    exe = seal(work)
    base = work/'face-v15-4-lab/pilot-eye/final'
    for k in CENTERS:
        src = work/'face-v15-3-lab/final'/k/'styled'
        dest = base/k
        previous = read_json(src/'capture.json')
        require(previous['renderer'] == digest(exe) and previous['model'] == digest(src/(k+'.glb')),
                'Expected registered V15.3 input')
        before = (src/(k+'.glb')).read_bytes()
        mixed, stats = bake(before, k)
        record(dest/(k+'.glb'), mixed, write)
        record(dest/'stage.age3d.at', (src/'stage.age3d.at').read_bytes(), write)
        scene = read_json(src/'studio.json')
        shots = ('front', 'angle35', 'gaze', 'blink')
        scene['shots'] = [s for s in scene['shots'] if s['name'] in shots]
        views = dict(studio=run_view(exe, dest, 'studio', scene, write, replay))
        comparisons = {}
        for name in shots:
            old = previous['views']['studio']['frames'][name]
            path = src/'studio'/(name+'.png')
            require(digest(path) == old['png'] and
                    old['mask'] == views['studio']['frames'][name]['mask'], 'Changed pose or coverage')
            current = rgb(dest/'studio'/(name+'.png'))
            delta = np.max(np.abs(rgb(path).astype(float)-current), axis=2)
            comparisons[name] = dict(changed_by_two=int((delta >= 2.).sum()), max_rgb=float(delta.max()))
        scene['shots'] = [s for s in scene['shots'] if s['name'] == 'front']
        lamp = scene['environment']['lights'][0]
        for key, sign in [('key_l', -1.), ('key_r', 1.)]:
            scene['environment']['lights'] = [dict(lamp, position=[1.6*sign, 2.45, 2.2], energy=18.)]
            views[key] = run_view(exe, dest, key, scene, write, replay)
        save(dest/'pilot.json', dict(renderer=digest(exe), model=digest(dest/(k+'.glb')),
                                     stats=stats, views=views), write)
        eyes = {tag: sample(rgb(folder/'front.png'), k) for tag, folder in (
            ('v153', src/'studio'), ('v154', dest/'studio'),
            ('key_l', dest/'key_l'), ('key_r', dest/'key_r'))}
        shift = [b['peak_xy'][0]-a['peak_xy'][0] for a, b in zip(eyes['key_l'], eyes['key_r'])]
        require(min(shift) > 0, 'Expected a reflected light moving with the key lamp')
        save(dest/'comparison.json', dict(eyes=eyes, delta=comparisons, horizontal_shift_px=shift,
             renderer=digest(exe), model=digest(dest/(k+'.glb')), source=previous['model']), write)
        print(k, shift, comparisons, flush=True)


def compare_front(work, write=False):
    """A separate, post-fit image diagnostic. Never used to choose an optical recipe."""
    lab = work/'face-v15-4-lab'
    result = {}
    for k, (expected, target) in REFS.items():
        folders = {'v153': work/'face-v15-3-lab/final'/k/'styled',
                   'v154': lab/'actors'/k/'styled', 'optics_only': lab/'pilot-eye/final'/k}
        ref = lab/'refs'/(k+'.png')
        photo = rgb(ref)
        require(digest(ref) == expected and photo.shape == (1254, 1254, 3), 'Reference changed')
        row = dict(reference=dict(sha256=expected, **centroid(photo[:627, :627], target)))
        x, y = CENTERS[k]
        for name, folder in folders.items():
            meta = read_json(folder/('pilot.json' if name == 'optics_only' else 'capture.json'))
            path = folder/'studio/front.png'
            pin = meta['views']['studio']['frames']['front']['png']
            require(digest(path) == pin, 'Changed front frame')
            row[name] = dict(sha256=pin, **centroid(rgb(path), [[x, y], [1024-x, y]]))
        result[k] = row
        print(k, {name: np.round(r['mean128'], 2).tolist() for name, r in row.items()})
    summary = dict(actors=result, protocol='Post-fit reference only. Manual 0-based pupil windows. '
                   'Upper half disc of radius 7.5% horizontal eye spacing, clipped above 5%. '
                   'Weighted centroid of encoded luma above thresholds 112, 128, 144. '
                   'Relative X right, Y down. The camera, light and capture are not matched.')
    save(lab/'pilot-eye/final/reference.json', summary, write)


if __name__ == '__main__':
    if sys.argv[1:] in (['--reference'], ['--reference', '--write']):
        compare_front(WORK, '--write' in sys.argv)
    elif len(sys.argv) == 2 and sys.argv[1] in ('--pilot', '--write', '--replay'):
        probe(WORK, write=sys.argv[1] == '--write', replay=sys.argv[1] == '--replay')
    else:
        unittest.main()

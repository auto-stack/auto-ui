"""V15.2 fixed-identity neutral regression. No fitting or new identity claims."""
from argparse import ArgumentParser
from hashlib import sha256
import json
from pathlib import Path

import numpy as np
from PIL import Image

from bake import WORK
from face_v8_calibration import BOXES, RIGS
from face_v9_camera import camera, measure_file, landmark_error
from face_v9_surface_review import record
from face_v10 import save
from face_v15 import CREDIT, PLAN
from face_v15_appearance import AGE_SHA, CAMERA_SHA, LABELS, render_controls, summarize
from face_v15_capture import iris, reconstruct
from face_v15_gaze import describe
from mv_measure import read_json, digest
from verify import require

FROZEN = '0d5fd4d6db480d82b01c7cfd47973384d97053659311ecb5a7368be36feca6d1'
STAGES = ('v10', 'v151', 'v152')
HISTORICAL = dict(v10='v10', v151='final')
FIELDS = ('origin', 'window', 'start', 'end', 'focal', 'principal', 'photo_sha256',
          'studio_sha256', 'xmp_sha256', 'image_size', 'pose', 'key')
GEOMETRY = ('ssaa', 'vertices', 'faces', 'targets', 'position', 'rotation',
            'scene_sha256', 'mask_iou', 'projection_gap_px')


def models(work, pose, previous, bake):
    """Reconstruct the exact V15.1 candidate before changing material response."""
    root = work/'face-v15-lab'/pose
    k = PLAN['cases'][pose]['actor']
    base = work/'face-v14-lab/actors'/k/'bare'/(k+'.glb')
    identity, look = (read_json(root/file) for file in ('identity.at', 'look.at'))
    stats = previous['cases'][pose]
    require(identity['pose'] == pose and identity['actor'] == k and
            look['skin']['anchor'] == 'A05' and look['skin']['gain_milli'] == stats['gain']
            and look['gaze'] == stats['gaze'], 'Changed registration, tint or gaze')
    v151 = reconstruct(base.read_bytes(), identity, look)
    v10 = work/'face-v10-lab/actors'/pose[4:7]/'base.glb'
    hashes = dict(v10=digest(v10), final=sha256(v151).hexdigest())
    expected = [r for r in previous['views'] if r['pose'] == pose]
    require(expected and all(r['stages'][s]['glb_sha256'] == h for s, h in hashes.items()
                             for r in expected), 'Baseline GLB drift')
    candidate, _ = bake(v151, k)
    # The optical signature packs positions, triangles, globe rows and their UVs.
    sig = describe(v151, pose)[4]
    require(sig == describe(candidate, pose)[4], 'Changed geometry or iris coordinates')
    inputs = dict(actor=k, base_sha256=digest(base), gain_milli=stats['gain'], anchor='A05',
                  geometry_iris_sha256=sig, identity_sha256=digest(root/'identity.at'),
                  look_sha256=digest(root/'look.at'))
    return dict(v10=v10, v151=v151, v152=candidate), inputs


def landmarks(work, row, photo, paths):
    """Same V15.1 photo crop, detector, distortion and denominator for all three stages."""
    folder = work/'nose-calibration'/RIGS[row['pose']][0]
    cam = camera(folder, row['key'])
    origin = np.array(row['origin'])
    box = np.rint(np.r_[row['start'], row['end']]).astype(int)
    eyes = iris(folder/(row['key']+'.jpg'), np.r_[origin, origin+row['window']])
    require(photo['ok'] and eyes is not None, 'Missing photo landmarks')
    results = {}
    for stage, path in paths.items():
        score = landmark_error(photo, measure_file(path, box), cam)
        if score['ok']:
            eye = iris(path, box, cam)
            require(eye is not None and len(score['error_px']) == 14, 'Incomplete observation')
            score['iris_px'] = np.linalg.norm(eye-eyes, axis=1).tolist()
            score['iris_pp'] = float(100.*np.mean(score['iris_px'])/photo['width_px'])
        results[stage] = score
    return results


def pixels(old, new):
    """Compare encoded bytes separately from decoded RGB. No image adjustment."""
    a, b = digest(old), digest(new)
    diff = dict(archived_png_sha256=a, byte_equal=a == b, changed_pixels=0,
                max_abs_rgb=0, mean_abs_rgb=0.)
    if a != b:
        with Image.open(old) as first, Image.open(new) as second:
            require(first.size == second.size, 'Changed image resolution')
            d = np.abs(np.asarray(first.convert('RGB'), dtype=np.int16)
                       - np.asarray(second.convert('RGB'), dtype=np.int16))
            diff.update(changed_pixels=int((d != 0).any(2).sum()),
                        max_abs_rgb=int(d.max()), mean_abs_rgb=float(d.mean()))
    return diff


def compare(row, prior, root, dest, work, source):
    pose, key = row['pose'], row['key']
    require(all(row[k] == prior[k] == source[k] for k in FIELDS), 'Unpaired camera')
    stages = row['stages']
    require(all(stages['v151'][k] == stages['v152'][k] for k in GEOMETRY),
            'Mismatched camera, coverage or geometry')
    paths = {s: dest/pose/s/(key+'.png') for s in STAGES}
    row['detector'] = landmarks(work, row, source['photo'], paths)
    row['legacy'] = {}
    old = dict(v10=root/'appearance'/pose/'bare', v151=root/'camera'/pose/'final')
    for stage, alias in HISTORICAL.items():
        info = prior['stages'][alias]
        frame = old[stage]/(key+'.png')
        require(info['renderer_sha256'] == AGE_SHA and digest(frame) == info['frame_sha256']
                and all(stages[stage][k] == info[k] for k in (*GEOMETRY, 'glb_sha256')),
                'Changed archived evidence or registration')
        delta = pixels(frame, paths[stage])
        reference = prior['appearance'][alias]
        detector = prior['detector'][alias]
        if delta['changed_pixels'] == 0:
            require(reference == row['appearance'][stage] and detector == row['detector'][stage],
                    'Measurement changed for identical pixels')
        row['legacy'][stage] = dict(delta, appearance=reference, detector=detector)
    row['means'] = summarize([row])


def score(rows):
    """Average cameras equally and make failed landmark frames visible."""
    require(rows, 'Empty cohort')
    good = [r for r in rows if all(r['detector'][s]['ok'] for s in STAGES)]
    metrics = ('mae', 'bias', 'zncc')
    regions = {s: {k: {m: float(np.mean([r['appearance'][s][k][m] for r in rows]))
                       for m in metrics} for k in BOXES} for s in STAGES}
    detector = {s: {m: float(np.mean([r['detector'][s][m] for r in good])) if good else None
                    for m in ('mean_pp', 'iris_pp')} for s in STAGES}
    return dict(frames=len(rows), paired_detections=len(good),
                means=summarize(rows), regions=regions, detector=detector)


def page(report):
    subset = dict(stages=STAGES, labels=LABELS, views=[
        {k: r[k] for k in ('pose', 'key', 'url', 'image_size', 'origin', 'window', 'start', 'end',
                           'appearance', 'means', 'detector', 'legacy')} for r in report['views']],
                  overall=report['overall'], by_pose=report['by_pose'])
    raw = json.dumps(subset, ensure_ascii=False, separators=(',', ':'), allow_nan=False)
    return Path(__file__).with_suffix('.html').read_text(encoding='utf8').replace(
        '@@DATA@@', raw.replace('<', r'\u003c')).encode('utf8')


def study(work, dest, age, build, bake, write=False, replay=False):
    root = work/'face-v15-lab'
    refs = work/'face-v10-lab/camera/report.json'
    require(digest(root/'cameras.json') == FROZEN and digest(refs) == CAMERA_SHA,
            'Frozen comparison set changed')
    previous, photos = read_json(root/'cameras.json'), read_json(refs)['views']
    require(previous['renderer'] == AGE_SHA and previous['version'] == '15.1', 'Wrong controls')
    rows, cases, by_pose = [], {}, {}
    for pose in PLAN['cases']:
        variants, cases[pose] = models(work, pose, previous, bake)
        current = render_controls(work, age, pose, variants, dest, write, replay,
                                  renderer_sha=build['renderer_sha256'])
        for row in current:
            old, = [r for r in previous['views'] if r['pose'] == pose and r['key'] == row['key']]
            source, = [r for r in photos if r['pose'] == pose and r['key'] == row['key']]
            compare(row, old, root, dest, work, source)
        by_pose[pose] = score(current)
        rows.extend(current)
    require(len(rows) == 6 and [(r['pose'], r['key']) for r in rows] ==
            [(r['pose'], r['key']) for r in previous['views']], 'Missing paired views')
    result = dict(version='15.2', camera_sha256=CAMERA_SHA, v151_sha256=FROZEN, credit=CREDIT,
                  renderer_sha256=build['renderer_sha256'], shader_sha256=build['shader_sha256'],
                  legacy_renderer_sha256=AGE_SHA, cases=cases, by_pose=by_pose, views=rows,
                  overall=score(rows), boxes_mm=BOXES, legacy_equal=sum(
                      r['legacy'][s]['byte_equal'] for r in rows for s in HISTORICAL),
                  protocol='Previously seen views. Unmatched photo lighting. Neutral bare AGE heads. '
                  'V15.1 and V15.2 share geometry, A05 skin gains and iris UV. One renderer for '
                  'all stages. Unadjusted 8-bit luma and 7 mm local ZNCC on scan windows. '
                  'Bias is AGE minus photo. Equal weight per region then per camera. '
                  'Detector error is a percentage of the photographed face width.')
    save(dest/'report.json', result, write)
    record(dest/'index.html', page(result), write)
    print('Legacy PNGs reproduced', result['legacy_equal'], '/ 12', flush=True)
    print(result['overall']['means'], result['overall']['detector'])
    return result


def run(work, write=False, replay=False):
    from face_v152 import bake
    from face_v152_runtime import seal
    work = work.resolve()
    root = work/'face-v15-2-lab'
    age = seal(work)
    build = read_json(root/'runtime/build.json')
    return study(work, root/'paired', age, build, bake, write, replay)


if __name__ == '__main__':
    parser = ArgumentParser(description=__doc__)
    parser.add_argument('--work', type=Path, default=WORK)
    flags = parser.add_mutually_exclusive_group()
    flags.add_argument('--write', action='store_true')
    flags.add_argument('--replay', action='store_true')
    run(**vars(parser.parse_args()))

"""Bake compact neutral controls, capture or replay V15.1 comparisons locally in AGE."""
from argparse import ArgumentParser
from hashlib import sha256
from pathlib import Path
import numpy as np
from PIL import Image

from bake import WORK
from face_v8_calibration import RIGS
from face_v9_camera import observer, camera, measure_file, landmark_error, FOCAL, SIDE
from face_v9_surface_review import record
from face_v10 import save
from face_v12_projection import mesh
from face_v15 import CREDIT, PLAN, SPEC, rebuild
from face_v15_measure import load, packed
import face_v15_skin as skin
import face_v15_gaze as gaze
import face_v15_appearance as controls
from mv_measure import read_json, digest
from verify import require


def iris(path, box, cam=None):
    with Image.open(path) as im:
        data = observer(np.array(im.crop(tuple(box)).convert('RGB')))
    if not data['ok']:
        return None
    p = np.array([data['points'][key] for key in ('eye_l', 'eye_r')]) + box[:2]
    if cam is not None:
        p = cam.project(cam.C + np.c_[(p-SIDE*.5)/FOCAL, np.ones(2)] @ cam.R)
    return p


def landmarks(work, root, row, source):
    """Analyze the captured pixels as a secondary check. Never adjust the mesh from this."""
    pose, key = row['pose'], row['key']
    folder = work/'nose-calibration'/RIGS[pose][0]
    cam = camera(folder, key)
    origin, size = np.asarray(row['origin']), np.asarray(row['window'])
    box = np.rint(np.r_[row['start'], row['end']]).astype(int)
    eyes = iris(folder/(key+'.jpg'), np.r_[origin, origin+size])
    require(eyes is not None and source['photo']['ok'], 'Lost photo landmarks')
    results = {}
    paths = {k: root/'camera'/pose/k/(key+'.png') for k in ('v14', 'fit', 'tone', 'final')}
    paths['v10'] = root/'appearance'/pose/'bare'/(key+'.png')
    for name, file in paths.items():
        obs = measure_file(file, box)
        score = landmark_error(source['photo'], obs, cam)
        if score['ok']:
            # Same detector bounds and pose for iris and contour points.
            eye = iris(file, box, cam)
            require(eye is not None, 'Iris observation changed')
            score['iris_px'] = np.linalg.norm(eye-eyes, axis=1).tolist()
            score['iris_pp'] = float(100.*np.mean(score['iris_px'])/source['photo']['width_px'])
        results[name] = score
    return results


def reconstruct(base, identity, look):
    """Replay the final neutral sample using only a V14 base and two Atom recipes."""
    fit, _, _ = rebuild(base, identity)
    tinted = skin.apply(fit, identity, look['skin'])
    return gaze.apply(tinted, identity['pose'], look['gaze'])


def variants(work, pose, write, replay):
    root = work/'face-v15-lab'
    rec, _, base, _ = load(work, pose)
    identity = root/pose/'identity.at'
    data = read_json(root/'depth.json')
    case = data['cases'][pose]
    require(data['config_sha256'] == digest(SPEC) and
            digest(identity) == case['folds'][case['paired']['fold']]['controls_sha256'], 'Changed fit')
    fit, _, _ = rebuild(base, read_json(identity))
    require(sha256(fit).hexdigest() == case['paired']['proxy_sha256'], 'Wrong fitted head')
    tone = skin.fit(work, pose, fit, write, replay)
    tinted = skin.apply(fit, rec, tone)
    eyes = gaze.fit(work, pose, tinted)
    final = gaze.apply(tinted, pose, eyes)
    params = packed(dict(skin=tone, gaze=eyes))
    record(root/pose/'look.at', params, write)
    for a, b in zip(mesh(fit, rec['actor']), mesh(final, rec['actor'])):
        require(np.array_equal(a, b), 'Appearance changed held geometry')
    return dict(v14=base, v14clay=controls.clay(base), fit=fit, fitclay=controls.clay(fit),
                tone=tinted, final=final), dict(bytes=len(params), gain=tone['gain_milli'],
                marks=len(tone['marks']), training=tone['train'], gaze=eyes)


def run(work, write=False, replay=False):
    work = work.resolve()
    root = work/'face-v15-lab'
    age = work/'face-v14-lab/runtime/age-asset.exe'
    require(digest(age) == PLAN['renderer_sha256'], 'Changed renderer')
    old = controls.run(work, write, replay)
    historical = read_json(work/'face-v10-lab/camera/report.json')['views']
    calibration = work/'face-v14-lab/calibration'
    scan = read_json(calibration/'report.json')['scans']
    rows, cases = [], {}
    for pose in PLAN['cases']:
        stages, info = variants(work, pose, write, replay)
        views = controls.render_controls(work, age, pose, stages, root/'camera', write, replay)
        for row in views:
            key = row['key']
            v10, = [r for r in old['views'] if r['pose'] == pose and r['key'] == key]
            src, = [r for r in historical if r['pose'] == pose and r['key'] == key]
            surface = scan[pose]['cameras'][key]
            require(surface['photo'] == row['photo_sha256'] and
                    all(row[k] == surface[k] == v10[k] for k in ('origin', 'window', 'start', 'end'))
                    and digest(calibration/pose/key/'clay.png') == surface['check']['frame_sha256'],
                    'Changed reference projection')
            row['scan'] = surface['check']
            row['photo'] = (Path('../nose-calibration')/RIGS[pose][0]/(key+'.jpg')).as_posix()
            for alias, stage in [('v10', 'bare'), ('v10clay', 'clay')]:
                row['appearance'][alias] = v10['appearance'][stage]
                row['stages'][alias] = v10['stages'][stage]
            require(len({s['scene_sha256'] for s in row['stages'].values()}) == 1 and
                    len({row['stages'][s]['mask_iou'] for s in ('fit', 'fitclay', 'tone', 'final')}) == 1,
                    'Unpaired view or material changed coverage')
            row['detector'] = landmarks(work, root, row, src)
        cases[pose] = dict(info, appearance=controls.summarize(views))
        rows.extend(views)
    common = [r for r in rows if all(item['ok'] for item in r['detector'].values())]
    summary = {s: {m: float(np.mean([r['detector'][s][m] for r in common]))
                   for m in ('mean_pp', 'iris_pp')} for s in rows[0]['detector']} if common else {}
    report = dict(version=PLAN['version'], credit=CREDIT, cases=cases, views=rows,
                  depth_sha256=digest(root/'depth.json'), controls_sha256=digest(root/'appearance/report.json'),
                  renderer=digest(age), camera_average=controls.summarize(rows),
                  paired_detections=len(common), detections=summary)
    save(root/'cameras.json', report, write)
    print('paired', len(common), summary)
    return report


if __name__ == '__main__':
    parser = ArgumentParser(description=__doc__)
    parser.add_argument('--work', type=Path, default=WORK)
    flags = parser.add_mutually_exclusive_group()
    flags.add_argument('--write', action='store_true')
    flags.add_argument('--replay', action='store_true')
    run(**vars(parser.parse_args()))

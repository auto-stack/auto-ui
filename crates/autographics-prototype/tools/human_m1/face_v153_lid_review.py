"""V15.3 independent orbital contacts and AGE optical visibility comparison."""
from argparse import ArgumentParser
from concurrent.futures import ProcessPoolExecutor
from pathlib import Path
from tempfile import TemporaryDirectory

import numpy as np
from bake import WORK, call
from face_v8_contacts import evaluate
from face_v9_surface_review import record
from face_v10 import render, save
from face_v13_eye_review import measure
from face_v152_capture import source, rig
from face_v152_runtime import seal
from face_v153_lid import (CONFIG, TARGETS, CHART, masks, parse, channel, readback, socket, curve,
                           UPPER, LOWER, surface_component, repack)
from mv_measure import read_json, digest, rgb
from verify import require

LAB = 'face-v15-3-lab'
MODES = ('old', 'bare')
TIMES = [0., 2.29, 2.31, 2.345, 2.38, 2.39, 2.397, 2.4, 2.403, 2.418,
         2.47, 2.515, 2.54, 3., 4.2, 5.25, 5.475, 5.7]


def profile(blob, k):
    """Guide distances in the local rest frame. Preserve z and y separately."""
    doc, buf = parse(blob)
    prim = doc['meshes'][0]['primitives'][0]
    uv = channel(doc, buf, prim['attributes']['TEXCOORD_0'])
    eye, detail = masks(uv)
    data = readback(blob, k, names=TARGETS)
    p, moves, faces, (time, keys) = data
    tags = np.full(len(p), -1, int)
    head = surface_component(p, faces, 520)[0]
    tags[eye] = 1
    tags[detail] = 3
    eyes = []
    for side in (-1, 1):
        group = eye & (side*p[:, 0] > 0.)
        center, radius = socket(p[group])
        pole = group & (p[:, 2] > center[2]) & (np.linalg.norm(uv-CHART, axis=1) < 2.e-5)
        require(pole.sum() == 64, 'Missing optical pole')
        axis = np.array([side, 1., 1.])
        x, y, z = ((p-center)*axis).T
        tags[head & (abs(x) < 19.) & (abs(y) < 16.) & (z > 1.)] = 0
        eyes.append((side, center, radius, pole, axis))
    rows = []
    for moment in TIMES:
        w = [np.interp(moment, time, v) for v in keys.T]
        pos = p+sum(a*d for a, d in zip(w, moves) if a)
        arc, margins, distances = [], [], []
        for side, c, radius, pole, axis in eyes:
            q = (pos-c)*axis
            tip = q[pole].mean(0)
            xx = np.r_[np.linspace(-7., 7., 57), tip[0]]
            a, b = (curve(q, g[side], xx) for g in (UPPER, LOWER))
            arc.extend((a-b)[:-1])
            margins.extend([a[-1, 1]-tip[1], tip[1]-b[-1, 1]])
            distances.extend(np.linalg.norm(np.vstack([a[:-1], b[:-1]]), axis=1)-radius)
        arc = np.asarray(arc)
        rows.append(dict(time_s=moment, vertical_mean_mm=float(arc[:, 1].mean()),
                         vertical_min_mm=float(arc[:, 1].min()),
                         depth_rms_mm=float(np.sqrt(np.mean(arc[:, 2]**2))),
                         mean_radius_offset_mm=float(np.mean(distances)),
                         min_pole_margin_mm=float(min(margins))))
    return data, tags, rows


def sweep(work, k, mode, write):
    root = work/LAB
    path = root/'actors'/k/mode/(k+'.glb')
    blob = path.read_bytes()
    data, tags, profiles = profile(blob, k)
    settings = read_json(work/'face-v14-lab/actors'/k/'build.json')['eye']
    shape = measure(blob, k, settings)
    require(shape['max_endpoint_error_mm'] < .02, 'Eye target changed')
    audit = evaluate(data, 'orbital', tags, TIMES, use_track=True)
    peak = {key: max(r['counts'][key] for r in audit['poses']) for key in audit['poses'][0]['counts']}
    flips = {key: max(r['flips'][key] for r in audit['poses']) for key in audit['poses'][0]['flips']}
    result = dict(source=digest(path), shape=shape, profiles=profiles, contacts=audit,
                  peak=peak, flips=flips)
    save(root/'contact'/k/mode/'sweep.json', result, write)
    print(k, mode, peak, flips, flush=True)
    return result


def probe(blob):
    d, b = parse(blob)
    extras = d['materials'][0]['extras']
    require(extras['age_cornea_v2'] is True, 'No V2 flag')
    extras['age_cornea_v2'] = False
    return repack(d, b, {})


def views(files):
    cfg = rig(files, 'studio', ('front', 'angle35', 'angle60', 'gaze', 'down', 'up'))
    front, a, b, *others = cfg['shots']
    cfg['shots'] = [dict(front, name='open'), dict(front, name='half', time=2.345),
                    dict(front, name='almost', time=2.39),
                    dict(front, name='blink', time=2.4), dict(a, name='blink35', time=2.4),
                    dict(b, name='blink60', time=2.4), *others]
    return cfg


def captures(work, k, mode, write, replay):
    root = work/LAB
    exe = seal(work)
    path = root/'actors'/k/mode/(k+'.glb')
    require(digest(path) == read_json(path.parent/'model.json')['sha256'], 'Input drift')
    if mode == 'old':
        require(digest(path) == digest(work/'face-v15-2-lab/actors'/k/'final'/(k+'.glb')), 'V15.2 drift')
    folder = root/'contact'/k/mode
    files = source(work, k)
    cfg = views(files)
    original = path.read_bytes()
    frames = {}
    for part, blob in [('v2', original), ('probe', probe(original))]:
        dest = folder/part
        record(dest/(k+'.glb'), blob, write)
        record(dest/'stage.age3d.at', files['stage'].read_bytes(), write)
        meta = render(exe, dest, cfg, write)
        if replay:
            with TemporaryDirectory(dir=dest) as tmp:
                out = Path(tmp)/'frames'
                report = call(exe, dest, 'check', 'portrait.age3d.at', out, '--ssaa', 2)
                require(report['passed'] and {r['name']: digest(out/r['file']) for r in report['shots']}
                        == meta['png'], 'Changed AGE pixels')
        frames[part] = meta
    require(frames['v2']['world'] == frames['probe']['world'], 'Changed scene')
    differences = {}
    for name in frames['v2']['png']:
        a, b = [rgb(folder/p/'frames'/(name+'.png')).astype(float) for p in ('v2', 'probe')]
        delta = abs(a-b).max(2)
        differences[name] = dict(pixels_ge2=int((delta >= 2.).sum()), max_rgb=float(delta.max()),
                                  sum_rgb=float(delta.sum()))
    print(k, mode, {key: v['pixels_ge2'] for key, v in differences.items()}, flush=True)
    return dict(frames=frames, visibility=differences)


def run(work, write=False, replay=False):
    work = work.resolve()
    root = work/LAB
    jobs = [(k, m) for k in ('f1', 'm1') for m in MODES]
    with ProcessPoolExecutor(max_workers=2) as pool:
        future = {(k, m): pool.submit(sweep, work, k, m, write) for k, m in jobs}
        actors = {k: {} for k in ('f1', 'm1')}
        for k, mode in jobs:
            actors[k][mode] = captures(work, k, mode, write, replay)
        for (k, mode), job in future.items():
            stats = job.result()
            actors[k][mode].update({i: stats[i] for i in ('shape', 'profiles', 'peak', 'flips')})
            actors[k][mode]['audit_sha256'] = digest(root/'contact'/k/mode/'sweep.json')
    for k, item in actors.items():
        a, b = [item[m] for m in MODES]
        require(a['frames']['v2']['world'] == b['frames']['v2']['world'], 'Different cameras')
        require(b['visibility']['blink']['pixels_ge2'] <= a['visibility']['blink']['pixels_ge2']
                and b['shape']['gap_z_rms_mm'] < a['shape']['gap_z_rms_mm']
                and not b['peak']['skin_skin'] and not b['flips']['skin'], 'Lid contact regression')
    result = dict(renderer=digest(seal(work)), config=digest(CONFIG), actors=actors,
                  frames=4*2*9, samples=TIMES,
                  protocol='Original vs V2 flag disabled, maximum RGB code delta >=2. The difference '
                  'probes visibility, not radiance. 18 contact samples per head use local orbital skin, '
                  'eye shell, lashes and wet film only. No brow or hair tests. Hidden contacts retained. '
                  'Radius offset is measured against the fitted sphere, not the true anterior shell.')
    save(root/'contact/report.json', result, write)
    return result


if __name__ == '__main__':
    cli = ArgumentParser(description=__doc__)
    cli.add_argument('--work', type=Path, default=WORK)
    flags = cli.add_mutually_exclusive_group()
    flags.add_argument('--write', action='store_true')
    flags.add_argument('--replay', action='store_true')
    run(**vars(cli.parse_args()))

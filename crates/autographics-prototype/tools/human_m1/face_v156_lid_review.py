"""V15.6 neutral and dynamic ocular checks. No original material or rig is written."""
from argparse import ArgumentParser
from concurrent.futures import ProcessPoolExecutor
from pathlib import Path
from tempfile import TemporaryDirectory

import numpy as np

from bake import WORK
from face_v8_contacts import evaluate
from face_v9_surface_review import record
from face_v10 import save
from face_v152_capture import run_view, source
from face_v152_runtime import seal
from face_v153_lid_guard import breakdown
from face_v153_lid_review import profile, probe, views, TIMES
from face_v156_lid import TARGETS, CONFIG
from mv_measure import read_json, digest, rgb
from verify import require

LAB = 'face-v15-6-lab'
KEYS = ('f1', 'm1')


def actor_path(work, k, pilot):
    root = work/LAB
    return ((root/'pilot-lid/final/native'/k if pilot else root/'actors'/k/'bare')/(k+'.glb'))


def endpoints(data, tags):
    """Evaluate all 13 isolated morph endpoints, including non-orbital ones."""
    p, moves, faces, _ = data
    key = np.arange(len(TARGETS), dtype=float)
    result = evaluate((p, moves, faces, (key, np.eye(len(key)))), 'orbital',
                      tags, key, use_track=True)
    for row, name in zip(result['poses'], TARGETS):
        row.pop('time_s')
        row['target'] = name
    return result


def audit(path, k):
    original = path.read_bytes()
    data, tags, rows = profile(original, k)
    track = evaluate(data, 'orbital', tags, TIMES, use_track=True)
    isolated = endpoints(data, tags)
    poses = track['poses'] + isolated['poses']
    peak = {name: max(r['counts'][name] for r in poses) for name in poses[0]['counts']}
    flips = {name: max(r['flips'][name] for r in poses) for name in poses[0]['flips']}
    closed, = [r for r in rows if r['time_s'] == 2.4]
    require(np.isfinite(data[0]).all() and np.isfinite(data[1]).all(), 'Nonfinite pose')
    return dict(sha256=digest(path), track=track, endpoints=isolated, profiles=rows, closed=closed,
                peak=peak, flips=flips, root_pairs=breakdown(original, k),
                skin_pass=not peak['skin_skin'] and not flips['skin'])


def shoot(work, exe, src, dest, k, write, replay):
    cfg = views(source(work, k))
    stage = source(work, k)['stage']
    blob = src.read_bytes()
    results = {}
    for name, raw in (('v2', blob), ('probe', probe(blob))):
        output = dest/name
        if write:
            output.mkdir(parents=True, exist_ok=True)
        if replay or (write and not (output/'meta.json').is_file()):
            with TemporaryDirectory(dir=output, prefix='capture-') as scratch:
                folder = Path(scratch)
                (folder/(k+'.glb')).write_bytes(raw)
                (folder/'stage.age3d.at').write_bytes(stage.read_bytes())
                meta = run_view(exe, folder, 'studio', cfg, True, False)
                for tag in meta['frames']:
                    record(output/(tag+'.png'), (folder/'studio'/(tag+'.png')).read_bytes(), write)
                record(output/'studio.age3d.at', (folder/'studio.age3d.at').read_bytes(), write)
                save(output/'meta.json', meta, write)
        meta = read_json(output/'meta.json')
        require(digest(output/'studio.age3d.at') == meta['world'] and
                set(meta['frames']) == {s['name'] for s in cfg['shots']} and
                all(digest(output/(tag+'.png')) == info['png'] for tag, info in meta['frames'].items()),
                'Optical probe changed')
        results[name] = meta
    require(results['v2']['world'] == results['probe']['world'], 'Camera drift')
    visibility = {}
    for tag, item in results['v2']['frames'].items():
        require(item['mask'] == results['probe']['frames'][tag]['mask'], 'Coverage drift')
        a, b = [rgb(dest/mode/(tag+'.png')).astype(float) for mode in ('v2', 'probe')]
        delta = abs(a-b).max(axis=2)
        visibility[tag] = dict(pixels_ge2=int((delta >= 2.).sum()), max_rgb=float(delta.max()))
    require(visibility['open']['pixels_ge2'] > 0, 'No optical signal')
    return dict(views=results, visibility=visibility)


def run(work, write=False, replay=False, pilot=False):
    exe = seal(work)
    root = work/LAB/('pilot-lid/final/checks' if pilot else 'contact')
    sources = {k: actor_path(work, k, pilot) for k in KEYS}
    cases = {}
    with ProcessPoolExecutor(max_workers=2) as pool:
        jobs = {k: pool.submit(audit, sources[k], k) for k in KEYS}
        for k in KEYS:
            cases[k] = shoot(work, exe, sources[k], root/k, k, write, replay)
        for k, job in jobs.items():
            result = job.result()
            require(digest(sources[k]) == result['sha256'], 'Changed actor')
            cases[k].update(result)
            save(root/k/'report.json', cases[k], write)
            print(k, result['peak'], result['flips'], cases[k]['visibility'], flush=True)
    report = dict(version='15.6', renderer=digest(exe), config=digest(CONFIG),
                  frame_count=len(KEYS)*len(views(source(work, 'f1'))['shots'])*2,
                  actors=cases, protocol='18 sampled poses and 13 isolated morph endpoints. '
                  'Skin self-intersections and flips separated from attachment crossings. '
                  'V2 versus disabled V2 with absolute RGB channel difference >= 2. '
                  'A zero difference cannot establish a complete seal or absence of hidden overlaps.')
    save(root/'report.json', report, write)
    return report


if __name__ == '__main__':
    parser = ArgumentParser(description=__doc__)
    parser.add_argument('--work', type=Path, default=WORK)
    parser.add_argument('--pilot', action='store_true')
    mode = parser.add_mutually_exclusive_group()
    mode.add_argument('--write', action='store_true')
    mode.add_argument('--replay', action='store_true')
    run(**vars(parser.parse_args()))

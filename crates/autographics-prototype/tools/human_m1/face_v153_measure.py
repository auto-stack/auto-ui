"""Compare the frozen reference contours to AGE masks, independent of face detection."""
from argparse import ArgumentParser
from pathlib import Path

import numpy as np
from PIL import Image

from bake import WORK
from face_v10 import save
from face_v12_measure import depth
from face_v12_projection import (PLAN, matrix, project, mesh, edges, reference,
                                 score, rig, intersections)
from face_v152_runtime import seal, LIGHTS
from face_v153 import ACTORS, MODES, LAB, inputs, scene, source
from mv_measure import read_json, digest
from verify import require

PAIRS = {'old': ['prior'], 'bare': ['control', 'styled']}


def read_inputs(work, k):
    root = work/LAB/'actors'/k
    files = source(work, k)
    _, _, previous = inputs(work, k)
    historical = read_json(previous)
    yaw = historical['calibration']['yaw']
    exe = digest(seal(work))
    captures, models, geometry = {}, {}, {}
    for mode in MODES:
        folder = root/mode
        path = folder/(k+'.glb')
        info = read_json(folder/'model.json')
        report = read_json(folder/'capture.json')
        require(report['renderer'] == exe and digest(path) == info['sha256'] == report['model'],
                'Mismatched AGE source')
        for light in LIGHTS:
            group = report['views'][light]
            require(read_json(folder/(light+'.json')) == scene(files, k, light, yaw)
                    and digest(folder/(light+'.age3d.at')) == group['world'], 'Rig changed')
            if captures:
                require(group['world'] == captures['old']['views'][light]['world'], 'Different lighting')
            for name, row in group['frames'].items():
                require(digest(folder/light/(name+'.png')) == row['png'], 'Changed frame')
        captures[mode] = report
        models[mode] = info
        geometry[mode] = mesh(path.read_bytes(), k)
    for group in (('old', 'shape', 'bare'), ('prior', 'control')):
        require(len({models[m]['material'] for m in group}) == 1, 'Material drift')
    for a, b in zip(geometry['shape'], geometry['bare']):
        require(np.array_equal(a, b), 'Neutral closure geometry changed')
    require(np.array_equal(geometry['old'][1], geometry['bare'][1]), 'Topology changed')
    for face, hairs in PAIRS.items():
        p, f = geometry[face]
        for stage in hairs:
            attached, tri = geometry[stage]
            require(np.array_equal(p, attached[:len(p)]) and np.array_equal(f, tri[:len(f)])
                    and tri[len(f):].min() >= len(p), 'Invalid hair prefix')
            geometry[stage] = (attached[len(p):], tri[len(f):]-len(p))
    for a, b in zip(geometry['prior'], geometry['control']):
        require(np.array_equal(a, b), 'Control strands moved')
    return models, captures, geometry, historical


def overlap(root, k, mode, view, checksum, pred):
    directory = root/mode/'studio'
    row, = [r for r in read_json(directory/'report.json')['shots'] if r['name'] == view]
    path = directory/row['subject_masks'][k]
    require(digest(path) == checksum, 'Changed subject mask')
    with Image.open(path) as im:
        actual = (np.asarray(im.convert('L')) > 128)[2::4, 2::4]
    require(pred.shape == actual.shape and actual.sum() > 10000, 'Missing coverage')
    iou = float((pred & actual).sum()/(pred | actual).sum())
    require(iou >= PLAN['mask_min_iou'], 'CPU projection differs from AGE '+mode+' '+view)
    return iou


def measure(work, k, write=False):
    models, captures, geometry, historical = read_inputs(work, k)
    root = work/LAB/'actors'/k
    base, f = geometry['old']
    ed = edges(f[(base[:, 1] > -106.)[f].all(1)])
    results = {}
    # Only the original oblique yaw matches the supplied plate. Opposite 45
    # is paired with the other AGE camera, never an invented reference view.
    for tag, prior in list(historical['views'].items())+[('right45', None)]:
        angle = prior['angle'] if prior else -45
        params = matrix(k, rig(k, angle))
        entry = dict(angle=angle, iou={}, hair={}, faces={})
        if prior:
            kind, reg = prior['kind'], prior['frame']
            ref = reference(work, k, kind)
            entry.update(kind=kind, frame=reg)
        def validate(mode, buf):
            pin = captures[mode]['views']['studio']['frames'][tag]['mask']
            entry['iou'][mode] = overlap(root, k, mode, tag, pin, buf > 0)
        hair_depth = {}
        for face, hairs in PAIRS.items():
            p, tri = geometry[face]
            xy, z = project(p, params)
            d = depth(xy, z, tri)
            validate(face, d)
            if face == 'bare':
                validate('shape', d)
            if prior:
                stats = score(xy, ed, reg, ref, kind)
                if face == 'old':
                    require(stats['xy'] == prior['cases']['bare']['xy']
                            and stats['mae_pp'] == prior['cases']['bare']['mae_pp'], 'Changed V14 reference frame')
                entry['faces'][face] = stats
            else:
                # Raw subpixel traces allow checking left/right consistency.
                left = historical['views']['left']
                rows = left['frame'][1]+left['frame'][2]*reference(work, k, 'oblique')['u']
                tr = intersections(xy, ed, rows)
                entry['faces'][face] = dict(xy=np.round(tr, 3).tolist())
            for mode in hairs:
                key = 'prior' if mode == 'control' else mode
                if key not in hair_depth:
                    hp, ht = geometry[key]
                    hair_depth[key] = depth(*project(hp, params), ht)
                hd = hair_depth[key]
                validate(mode, np.maximum(d, hd))
                occupied = (hd>d) & (d>0)
                # A fixed face-height band makes hair crossing the face measurable.
                _, top, span = (prior or historical['views']['left'])['frame']
                y = (2.*np.arange(len(d))+1.25-top)/span
                mask = (d>0) & ((y >= .435) & (y < .71))[:, None]
                entry['hair'][mode] = dict(middle_pct=float(100.*occupied[mask].mean()),
                                            total_pct=float(100.*occupied.sum()/(d>0).sum()))
        results[tag] = entry
    for key in ('old', 'bare'):
        a = np.array(results['left']['faces'][key]['xy'])
        b = np.array(results['right45']['faces'][key]['xy'])
        results['right45']['faces'][key]['mirror_mae_px'] = float(abs(a[:, 0]+b[:, 1]-1024.).mean())
    yaw = historical['calibration']['yaw']
    matched = ['front', 'angle'+str(yaw), 'profile']
    perf = dict(views=results, matched=matched, actor=k, refs=historical['refs'],
                minimum_iou=min(min(s['iou'].values()) for s in results.values()),
                models={m: models[m]['sha256'] for m in MODES},
                frames=sum(len(l['frames']) for m in captures.values() for l in m['views'].values()))
    save(root/'measurement.json', perf, write)
    print(k, 'matched', [[round(results[t]['faces'][m]['mae_pp'], 4)
                          for m in ('old','bare')] for t in matched], perf['minimum_iou'], flush=True)
    return perf


if __name__ == '__main__':
    cli = ArgumentParser(description=__doc__)
    cli.add_argument('--work', type=Path, default=WORK)
    cli.add_argument('--actor', choices=ACTORS)
    cli.add_argument('--write', action='store_true')
    args = cli.parse_args()
    for actor in ([args.actor] if args.actor else ACTORS):
        measure(args.work.resolve(), actor, args.write)

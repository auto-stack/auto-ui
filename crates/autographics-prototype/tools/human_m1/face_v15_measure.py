"""Paired HSRD study on fixed V9 registration. No holdout camera or detector in solve()."""
from argparse import ArgumentParser
from hashlib import sha256
import json
from pathlib import Path

import numpy as np

from bake import WORK
from face_v8_calibration import raster, source
from face_v9_inputs import mapped
from face_v9_measure import depth_scores
from face_v9_surface_review import record
from face_v10 import save
from face_v12_projection import mesh
from face_v15 import (BASE, CREDIT, PLAN, SPEC, anchors, geometry, rasterize, rebuild,
                      solve, split)
from face_v15_regions import measure
from mv_measure import read_json, digest
from verify import require


def load(work, pose):
    case = PLAN['cases'][pose]
    k = case['actor']
    folder = work/'face-v9-lab'/'registered'/pose
    prior = work/'face-v10-lab'/'actors'/pose[4:7]/(k+'.glb')
    base = work/'face-v14-lab'/'actors'/k/'bare'/(k+'.glb')
    for name, path in [('anchors', folder/'anchors.json'), ('scan', folder/'scan.npy'),
                       ('v10', prior), ('v14', base)]:
        require(digest(path) == case[name], 'Unregistered '+name)
    rec = read_json(folder/'anchors.json')
    require(rec['pose'] == pose and rec['actor'] == k, 'Wrong subject')
    scan = np.load(folder/'scan.npy', allow_pickle=False)
    return rec, scan, base.read_bytes(), prior


def scores(grids, hidden):
    return {k: row['holdout'] for k, row in depth_scores(grids, hidden).items()}


def packed(recipe):
    return (json.dumps(recipe, allow_nan=False, sort_keys=True, separators=(',', ':'))+'\n').encode()


def evaluate(work, pose, write):
    dest = work/'face-v15-lab'/pose
    rec, scan, blob, prior = load(work, pose)
    _, rig, audit, raw, tri = source(work/'nose-calibration', pose)
    require(np.array_equal(scan, raster(raw, tri, 100), equal_nan=True)
            and set(rig['fit_cameras']) == set(rec['training'])
            and not set(rec['training']) & set(rig['test_cameras']), 'Unregistered depth or training split')
    inputs = geometry(blob, rec)
    q, f, _, _ = inputs
    points = anchors(work, rec, q)
    delta = {k: (np.array(v['source'])-rec['points'][k]['source']).tolist() for k, v in points.items()}
    old, t = mesh(prior.read_bytes(), rec['actor'])
    v10 = rasterize(mapped(rec, old), t)
    v14 = rasterize(q, f)
    cfg = BASE['scan_split']
    folds = []
    covered = np.zeros(scan.shape[:2], dtype=int)
    oof = {key: scan.copy() for key in ('coarse', 'v15')}
    for fold in range(cfg['modulus']):
        held = split(scan, fold)
        recipe, coarse, moved = solve(inputs, points, rec, scan, fold)
        proxy, replay, checks = rebuild(blob, recipe)
        require(np.linalg.norm(moved-replay, axis=1).max() < .0002, 'Reconstruction mismatch')
        grids = dict(scan=scan, v14=v14, coarse=rasterize(coarse, f), v15=rasterize(replay, f))
        for key in oof:
            oof[key][held] = grids[key][held]
        covered += held
        row = dict(fold=fold, mesh=checks, step=recipe['step'], cells=recipe['detail_cells'],
                   controls_sha256=sha256(packed(recipe)).hexdigest(), depth=scores(grids, held))
        folds.append(row)
        if fold == cfg['fold']:
            # Historical V10 consumed all the other folds. Only this one is comparable.
            poisoned = scan.copy()
            poisoned[held, 2] = 12345.
            require(solve(inputs, points, rec, poisoned, fold)[0] == recipe, 'Holdout reached solver')
            receipt = packed(recipe)
            record(dest/'identity.at', receipt, write)
            paired = dict(fold=fold, depth=scores(dict(grids, v10=v10), held),
                          geometry=measure(dict(grids, v10=v10), held),
                          bytes=len(receipt), poison_replay=True, proxy_sha256=sha256(proxy).hexdigest())
            require(paired['depth']['total']['shared'] == 1498, 'Lost paired depth coverage')
        print(pose, fold, round(row['depth']['total']['v15']['mean'], 5), flush=True)
    require(np.all(covered == 1), 'Overlapping or incomplete holdouts')
    all_oof = dict(scan=scan, v14=v14, **oof)
    # Pool individual samples, not the means of unequally sized folds.
    pooled = {k: v['all'] for k, v in depth_scores(all_oof, split(scan, cfg['fold'])).items()}
    require(pooled['total']['shared'] == 7842, 'Incomplete out-of-fold evaluation')
    return dict(actor=rec['actor'], transferred_source_mm=delta, training=rig['fit_cameras'],
                views=audit['qualified_holdout_cameras'], paired=paired, folds=folds, pooled=pooled)


def run(work, write=False):
    cases = {pose: evaluate(work, pose, write) for pose in PLAN['cases']}
    report = dict(version=PLAN['version'], credit=CREDIT, config_sha256=digest(SPEC),
                  units='mm', protocol='Known subjects and fixed registration. Depth solver holdout only. '
                  'Paired V10 limited to fold 2. Pooled values are from five distinct fits per subject.',
                  cases=cases)
    save(work/'face-v15-lab/depth.json', report, write)
    return report


if __name__ == '__main__':
    parser = ArgumentParser(description=__doc__)
    parser.add_argument('--work', type=Path, default=WORK)
    parser.add_argument('--write', action='store_true')
    run(**vars(parser.parse_args()))

"""Post-review V15.3 lash-root transport experiment. Never edit the original build."""
from argparse import ArgumentParser
from concurrent.futures import ProcessPoolExecutor
from hashlib import sha256
from pathlib import Path
from tempfile import TemporaryDirectory

import numpy as np
from scipy.spatial import cKDTree

from bake import WORK, call
from face_v8_contacts import evaluate
from face_v9_surface_review import record
from face_v10 import render, save
from face_v152_capture import source
from face_v152_runtime import seal
from face_v153_lid import TARGETS, parse, repack, channel, readback, masks, surface_component
from face_v153_lid_review import LAB, TIMES, profile, probe, views
from mv_measure import read_json, digest, rgb
from verify import require
from verify_nose import _crosses

NAME = 'contact-guard'
BLINK = TARGETS.index('blink')
RATIOS = (1.18, 1.)


def selection(blob, p, faces):
    doc, buf = parse(blob)
    pr = doc['meshes'][0]['primitives'][0]
    uv = channel(doc, buf, pr['attributes']['TEXCOORD_0'])
    eye, detail = masks(uv)
    head = surface_component(p, faces, 520)[0]
    skin = head & (abs(abs(p[:, 0])-30.) < 22.) & (abs(p[:, 1]-37.) < 18.) & (p[:, 2] > -26.)
    labels = np.full(len(p), -1, int)
    labels[skin] = 0
    groups = []
    for side in (-1, 1):
        rows = np.flatnonzero(detail & (side*p[:, 0] > 0.))
        require(len(rows) == 2042 and np.allclose(uv[rows[:1872]], [.947, .125])
                and np.allclose(uv[rows[1872:]], [.962, .125]), 'Changed lash layout')
        labels[rows[:1272]] = 1
        labels[rows[1272:1872]] = 2
        labels[rows[1872:]] = 3
        groups.extend([g.reshape(-1, 6, 2) for g in (rows[:1272], rows[1272:1872])])
    selected = (labels[faces].min(1) >= 0) & (labels[faces].min(1) == labels[faces].max(1))
    return skin, groups, faces[selected], labels[faces[selected, 0]]


def breakdown(blob, k):
    p, m, faces, _ = readback(blob, k, names=TARGETS)
    skin, groups, tri, label = selection(blob, p, faces)
    closed = p+m[BLINK]
    cuts = _crosses(closed[tri])
    keys = np.sort(label[cuts], axis=1)
    # Distances to nearest skin sample are upper bounds on distance to skin.
    tree = cKDTree(closed[skin])
    roots = np.vstack([closed[rows[:, 0]].mean(1) for rows in groups])
    distance = tree.query(roots)[0]
    return dict(skin_upper=int(((keys[:, 0] == 0) & (keys[:, 1] == 1)).sum()),
                skin_lower=int(((keys[:, 0] == 0) & (keys[:, 1] == 2)).sum()),
                skin_film=int(((keys[:, 0] == 0) & (keys[:, 1] == 3)).sum()),
                root_to_vertex_p95_mm=float(np.quantile(distance, .95)))


def bake(shape, bare, k):
    """Move each blink ribbon rigidly with skin displacement at its original root."""
    doc, buf = parse(bare)
    pr = doc['meshes'][0]['primitives'][0]
    idx = pr['targets'][BLINK]['POSITION']
    delta = channel(doc, buf, idx).copy()
    p, m, faces, _ = readback(bare, k, names=TARGETS)
    q, n, f, _ = readback(shape, k, names=TARGETS)
    require(np.array_equal(p, q) and np.array_equal(faces, f), 'Changed corneal frame')
    before, after = q+n[BLINK], p+m[BLINK]
    skin, groups, _, _ = selection(bare, p, faces)
    tree = cKDTree(before[skin])
    maximum = 0.
    for order, rows in enumerate(groups):
        root = before[rows[:, 0]].mean(1)
        dist, near = tree.query(root, k=5)
        weights = 1./(.05+dist*dist)
        weights /= weights.sum(1, keepdims=True)
        movement = np.einsum('ij,ijk->ik', weights, (after-before)[skin][near])
        moved = before[rows]+movement[:, None, None, :]*RATIOS[order % 2]
        maximum = max(maximum, float(np.linalg.norm(moved-after[rows], axis=-1).max()))
        delta[rows] = (moved-p[rows])*.001
    require(maximum < 1.5, 'Unexpected offset')
    out = repack(doc, buf, {idx: delta})
    final, b = parse(out)
    for i in range(len(doc['accessors'])):
        if i != idx:
            require(np.array_equal(channel(doc, buf, i), channel(final, b, i)), 'Unrelated change')
    require(final['materials'] == doc['materials'] and final['images'] == doc['images']
            and final['animations'] == doc['animations'], 'Changed appearance')
    return out, maximum


def audit(work, k, write):
    root = work/LAB
    actor = root/'actors'/k
    before = (actor/'shape'/(k+'.glb')).read_bytes()
    after = (actor/'bare'/(k+'.glb')).read_bytes()
    blob, distance = bake(before, after, k)
    models = dict(old=(actor/'old'/(k+'.glb')).read_bytes(), bare=after, guard=blob)
    compare = {m: breakdown(b, k) for m, b in models.items()}
    data, tags, rows = profile(blob, k)
    contacts = evaluate(data, 'orbital', tags, TIMES, use_track=True)
    peak = {s: max(row['counts'][s] for row in contacts['poses']) for s in contacts['poses'][0]['counts']}
    flips = {s: max(row['flips'][s] for row in contacts['poses']) for s in contacts['poses'][0]['flips']}
    require(not flips['skin'] and not peak['skin_skin'] and
            rows == read_json(root/'contact'/k/'bare/sweep.json')['profiles'], 'Closure drift')
    stats = dict(compare=compare, peak=peak, flips=flips, max_shift_mm=distance,
                 sources={m: sha256(b).hexdigest() for m, b in models.items()})
    save(root/NAME/k/'check.json', dict(**stats, contacts=contacts), write)
    print(k, compare, peak, flips, flush=True)
    return stats


def shoot(work, k, write, replay):
    root, exe = work/LAB, seal(work)
    actor = root/'actors'/k
    shape = (actor/'shape'/(k+'.glb')).read_bytes()
    bare = (actor/'bare'/(k+'.glb')).read_bytes()
    blob, _ = bake(shape, bare, k)
    old = read_json(root/'contact/report.json')['actors'][k]['bare']
    files = source(work, k)
    cfg = views(files)
    folder = root/NAME/k
    frames = {}
    for name, raw in [('v2', blob), ('probe', probe(blob))]:
        dest = folder/name
        record(dest/(k+'.glb'), raw, write)
        record(dest/'stage.age3d.at', files['stage'].read_bytes(), write)
        table = render(exe, dest, cfg, write)
        require(table['world'] == old['frames'][name]['world'] and
                all(table['png'][tag] == old['frames'][name]['png'][tag]
                    for tag in ('open', 'down', 'up', 'gaze')), 'Changed non-blink image')
        if replay:
            with TemporaryDirectory(dir=dest) as tmp:
                target = Path(tmp)/'frames'
                check = call(exe, dest, 'check', 'portrait.age3d.at', target, '--ssaa', 2)
                require(check['passed'] and all(digest(target/(tag+'.png')) == value
                                              for tag, value in table['png'].items()), 'Replay drift')
        frames[name] = table
    visibility = {}
    for tag in frames['v2']['png']:
        actual, probe_rgb = [rgb(folder/part/'frames'/(tag+'.png')).astype(float) for part in ('v2', 'probe')]
        visibility[tag] = int((abs(actual-probe_rgb).max(2) >= 2.).sum())
    print(k, visibility, flush=True)
    return dict(frames=frames, visibility=visibility)


def root_distance(points, tri):
    """Exact point-to-triangle minimum inside the cropped orbit skin."""
    mid = tri.mean(axis=1)
    radius = float(np.max(np.linalg.norm(tri-mid[:, None], axis=2)))
    tree = cKDTree(mid)
    # The closest centroid is on a triangle and bounds the true distance.
    upper = tree.query(points)[0]
    neighbors = tree.query_ball_point(points, upper+radius+1.e-8)
    idx = np.repeat(np.arange(len(points)), [len(n) for n in neighbors])
    pts = points[idx]
    t = tri[np.concatenate(neighbors)]
    edge = np.roll(t, -1, axis=1)-t
    delta = pts[:, None]-t
    u = (edge*delta).sum(2)/np.maximum(1.e-12, (edge*edge).sum(2))
    near = np.linalg.norm(delta-np.clip(u, 0., 1.)[..., None]*edge, axis=2).min(axis=1)
    n = np.cross(edge[:, 0], edge[:, 1])
    n /= np.maximum(1.e-12, np.linalg.norm(n, axis=1)[:, None])
    inside = ((np.cross(edge, delta)*n[:, None]).sum(2) >= 0.).all(axis=1)
    plane = abs((n*delta[:, 0]).sum(1))
    result = np.full(len(points), np.inf)
    np.minimum.at(result, idx, np.where(inside, plane, near))
    return dict(count=len(points), mean_mm=float(result.mean()),
                p95_mm=float(np.quantile(result, .95)), max_mm=float(result.max()))


def clearance(work, write):
    root = work/LAB
    report = {}
    for k in ('f1', 'm1'):
        report[k] = {}
        for mode in ('old', 'bare', 'guard'):
            folder = root/NAME/k/'v2' if mode == 'guard' else root/'actors'/k/mode
            path = folder/(k+'.glb')
            blob = path.read_bytes()
            p, m, f, _ = readback(blob, k, names=TARGETS)
            _, groups, tri, label = selection(blob, p, f)
            closed = p+m[BLINK]
            record_row = dict(source=digest(path))
            for i, layer in enumerate(('upper', 'lower')):
                points = np.vstack([closed[g[:, 0]].mean(1) for g in groups[i::2]])
                record_row[layer] = root_distance(points, closed[tri[label == 0]])
            report[k][mode] = record_row
        print(k, report[k], flush=True)
    save(root/NAME/'root-distance.json', dict(actors=report,
         protocol='Unsigned closed lash root midpoint to nearest orbital skin triangle, mm. '
                  'Cannot distinguish buried from detached roots.'), write)


def run(work, write=False, replay=False):
    work = work.resolve()
    actors = {}
    with ProcessPoolExecutor(max_workers=2) as pool:
        jobs = {k: pool.submit(audit, work, k, write) for k in ('f1', 'm1')}
        for k in jobs:
            actors[k] = shoot(work, k, write, replay)
        for k, job in jobs.items():
            actors[k].update(job.result())
    save(work/LAB/NAME/'report.json', dict(actors=actors, ratios=RATIOS, frame_count=36,
         protocol='Post-review lash root displacement. Optical probe is V2 vs V1 max absolute RGB '
                  'difference >= 2. Upper/lower/film pairs at full blink, peak from 18 sampled poses. '
                  'Fewer crossings cannot rule out floating roots.'), write)


if __name__ == '__main__':
    cli = ArgumentParser(description=__doc__)
    cli.add_argument('--work', type=Path, default=WORK)
    cli.add_argument('--distances', action='store_true')
    opts = cli.add_mutually_exclusive_group()
    opts.add_argument('--write', action='store_true')
    opts.add_argument('--replay', action='store_true')
    args = cli.parse_args()
    if args.distances:
        clearance(args.work.resolve(), args.write)
    else:
        run(args.work, args.write, args.replay)

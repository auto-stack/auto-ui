"""Assemble V15.3 heads and paired controls in the local AGE research workspace."""
from argparse import ArgumentParser
from hashlib import sha256
from pathlib import Path

import numpy as np

from bake import WORK
from face_v9_surface_review import record
from face_v10 import save
from face_v11 import signed, TARGETS
from face_v12 import angles, view
from face_v12_projection import rig as camera, mesh
from face_v12_runtime import atlas
from face_v152_capture import source, rig, run_view, FULL, LIGHTS
from face_v152_runtime import seal
from face_v153_shape import ACTORS, inputs, solve, bake, SPEC
from mv_measure import read_json, digest
from nose_v5_mesh import parse, channel, repack
from verify import require

LAB = 'face-v15-3-lab'
MODES = ('old', 'prior', 'shape', 'bare', 'control', 'styled')
LEGACY = dict(old='final', prior='hair152')


def old_groom(styled, bare):
    """Replace only the head geometry prefix. Keep every V15.2 hair vertex and atlas bit."""
    src, buf = parse(styled)
    doc, data = parse(bare)
    old, new = [model['meshes'][0]['primitives'][0] for model in (src, doc)]
    updates = {}
    for a, b in [(old['attributes'], new['attributes']), *zip(old['targets'], new['targets'])]:
        for name in ('POSITION', 'NORMAL'):
            values = channel(src, buf, a[name]).copy()
            prefix = channel(doc, data, b[name])
            values[:len(prefix)] = prefix
            updates[a[name]] = values
    return repack(src, buf, updates)


def validate_prefix(bare, styled):
    doc, data = parse(bare)
    full, buf = parse(styled)
    a, b = [model['meshes'][0]['primitives'][0] for model in (doc, full)]
    require(all(doc.get(k) == full.get(k) for k in ('materials', 'samplers', 'nodes', 'animations', 'skins'))
            and len(a['targets']) == len(b['targets']) == len(TARGETS), 'Hair changed scene or animation')
    n = len(channel(doc, data, a['attributes']['POSITION']))
    for left, right in [(a['attributes'], b['attributes']), *zip(a['targets'], b['targets'])]:
        for attr in left:
            require(np.array_equal(channel(doc, data, left[attr]), channel(full, buf, right[attr])[:n]),
                    'Changed head stream '+attr)
    before = channel(doc, data, a['indices']).ravel()
    after = channel(full, buf, b['indices']).ravel()
    require(np.array_equal(before, after[:len(before)]) and after[len(before):].min() >= n,
            'Invalid hair connectivity')


def prepare(work, k, write, steps):
    from face_v153_lid import bake as eyelid, CONFIG as LID
    from face_v153_hair import bake as hair, SPEC as HAIR
    root = work/LAB/'actors'/k
    base, prior, measurement = inputs(work, k)
    old = base.read_bytes()
    def put(name, blob, **meta):
        folder = root/name
        record(folder/(k+'.glb'), blob, write)
        stats = signed(blob, targets=len(TARGETS))
        save(folder/'model.json', dict(**stats, sha256=sha256(blob).hexdigest(), bytes=len(blob), **meta), write)
        print(k, name, len(blob), flush=True)
    if 'old' in steps:
        put('old', old)
    if 'prior' in steps:
        put('prior', prior.read_bytes())
    if 'shape' in steps:
        recipe = solve(work, k, *mesh(old, k), read_json(measurement))
        save(root/'shape.at', recipe, write)
        shaped, stats = bake(old, k, recipe)
        put('shape', shaped, shape=stats, plan=digest(SPEC))
    if 'bare' in steps:
        recipe = read_json(root/'shape.at')
        lid, contact = eyelid(old, k)
        final, stats = bake(lid, k, recipe)
        require(np.array_equal(mesh(final, k)[0], mesh((root/'shape'/(k+'.glb')).read_bytes(), k)[0]),
                'Lid edit moved neutral vertices')
        put('bare', final, lid=contact, shape=stats, controls=digest(LID))
    if 'control' in steps or 'styled' in steps:
        bare = (root/'bare'/(k+'.glb')).read_bytes()
        for name in ('control', 'styled'):
            if name not in steps:
                continue
            if name == 'control':
                result = old_groom(prior.read_bytes(), bare)
                params = {'previous': digest(prior)}
            else:
                result, params = hair(bare, k)
                params['file'] = digest(HAIR)
            validate_prefix(bare, result)
            require(atlas(result) == atlas(prior.read_bytes()), 'Changed V15.2 hair or skin atlas')
            put(name, result, hair=params)
            del result


def scene(files, k, light, yaw):
    if light == 'studio':
        shots = list(dict.fromkeys([view(a) for a in angles(yaw)]+list(FULL)+['up', 'down', 'open', 'side']))
    else:
        shots = ['front', 'angle35']
    cfg = rig(files, light, shots)
    if light == 'studio':
        for angle in angles(yaw):
            require(dict(camera(k, angle), name=view(angle)) in cfg['shots'], 'Changed matched camera')
        cfg['shots'].append(dict(camera(k, -45), name='right45'))
    return cfg


def capture(work, k, write, replay, steps):
    exe = seal(work)
    root = work/LAB/'actors'/k
    files = source(work, k)
    yaw = read_json(files['measurement'])['calibration']['yaw']
    for name in steps:
        folder = root/name
        model = digest(folder/(k+'.glb'))
        require(model == read_json(folder/'model.json')['sha256'], 'Changed capture source')
        record(folder/'stage.age3d.at', files['stage'].read_bytes(), write)
        views = {}
        for light in LIGHTS:
            cfg = scene(files, k, light, yaw)
            log = run_view(exe, folder, light, cfg, write, replay)
            if name in LEGACY:
                history = work/'face-v15-2-lab/actors'/k/LEGACY[name]
                ref = read_json(history/'capture.json')['views'][light]
                for tag, row in ref['frames'].items():
                    require(log['frames'][tag] == row, 'Historical PNG or mask drift '+tag)
            views[light] = log
        save(folder/'capture.json', dict(model=model, renderer=digest(exe), views=views), write)
        print('AGE', k, name, sum(len(v['frames']) for v in views.values()), flush=True)


def run(work, k, step, write, replay, modes):
    if step in ('all', 'build'):
        prepare(work, k, write, modes)
    if step in ('all', 'capture'):
        capture(work, k, write, replay, modes)


if __name__ == '__main__':
    parser = ArgumentParser(description=__doc__)
    parser.add_argument('--actor', choices=ACTORS)
    parser.add_argument('--step', choices=('build', 'capture', 'all'), default='all')
    parser.add_argument('--modes', choices=MODES, nargs='+', default=MODES)
    parser.add_argument('--work', type=Path, default=WORK)
    action = parser.add_mutually_exclusive_group()
    action.add_argument('--write', action='store_true')
    action.add_argument('--replay', action='store_true')
    args = parser.parse_args()
    for actor in ([args.actor] if args.actor else ACTORS):
        run(args.work.resolve(), actor, args.step, args.write, args.replay, args.modes)

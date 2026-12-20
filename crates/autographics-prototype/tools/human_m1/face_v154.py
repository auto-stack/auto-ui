"""V15.4 AGE adult portrait build, controls and native GPU replay."""
from argparse import ArgumentParser
from hashlib import sha256
from pathlib import Path

import numpy as np

from bake import WORK
from face_v9_surface_review import record
from face_v10 import save
from face_v12_runtime import atlas
from face_v152_capture import source, run_view
from face_v152_runtime import seal, LIGHTS
from face_v153 import scene, old_groom, validate_prefix, ACTORS
from face_v154_tissue import bake as tissue, PLAN as TISSUE
from face_v154_eye import bake as eyes
from face_v154_skin import bake as dermis
from face_v154_hair import bake as hair
from mv_measure import read_json, digest
from nose_v5_mesh import parse, channel
from verify import require

ROOT = WORK/'face-v15-4-lab'
PREV = WORK/'face-v15-3-lab'/'final'
PLAN = read_json(Path(__file__).with_suffix('.at'))
NEW = ('shape', 'bare', 'control', 'matched', 'styled')
OLD = ('old', 'prior')
MODES = OLD + NEW


def folder(k, mode):
    if mode in OLD:
        return PREV/k/('bare' if mode == 'old' else 'styled')
    return ROOT/'actors'/k/mode


def verify_pair(before, after):
    """No geometric, animation, binding or topology drift across a material pair."""
    d, x = parse(before)
    e, y = parse(after)
    for key in ('meshes', 'skins', 'nodes', 'animations', 'materials', 'textures', 'accessors'):
        require(d[key] == e[key], 'Material pair drift '+key)
    attr = d['meshes'][0]['primitives'][0]['attributes']
    for i in range(len(d['accessors'])):
        lo, hi = channel(d, x, i), channel(e, y, i)
        if i == attr['COLOR_0']:
            uv = channel(d, x, attr['TEXCOORD_0'])
            changed = (lo != hi).any(axis=1)
            require(changed.any() and (abs(uv[changed]-[.978, .125]) < .00005).all(),
                    'Unexpected vertex tint')
        else:
            require(np.array_equal(lo, hi), 'Unexpected stream drift')
    require(atlas(before)[1] == atlas(after)[1], 'Normal map changed')


def build(k, write):
    def put(mode, result, **stats):
        path = folder(k, mode)
        record(path/(k+'.glb'), result, write)
        save(path/'model.json', dict(sha256=sha256(result).hexdigest(), bytes=len(result),
             parent=TISSUE[k]['source'], **stats), write)
        print('build', k, mode, len(result), flush=True)
    prior = folder(k,'prior')/(k+'.glb')
    require(digest(prior) == PLAN[k]['styled'], 'Changed styled V15.3')
    old = (folder(k,'old')/(k+'.glb')).read_bytes()
    shape, geometry = tissue(old, k)
    require(atlas(old) == atlas(shape), 'Changed control material')
    put('shape', shape, tissue=geometry)
    skin, surface = dermis(shape, k)
    bare, optics = eyes(skin, k)
    verify_pair(shape, bare)
    put('bare', bare, tissue=geometry, surface=surface, optics=optics)
    del skin, old
    control = old_groom(prior.read_bytes(), shape)
    validate_prefix(shape, control)
    put('control', control, old_hair=digest(prior))
    matched, stats = hair(shape, k)
    validate_prefix(shape, matched)
    require(atlas(matched) == atlas(control) == atlas(prior.read_bytes()), 'Unmatched atlas')
    put('matched', matched, hair=stats)
    del control
    styled, stats = hair(bare, k, material='fiber')
    validate_prefix(bare, styled)
    verify_pair(matched, styled)
    put('styled', styled, hair=stats, surface=surface, optics=optics, tissue=geometry)


def capture(k, modes, write, replay):
    exe = seal(WORK)
    files = source(WORK, k)
    yaw = read_json(files['measurement'])['calibration']['yaw']
    require(yaw == PLAN[k]['yaw'], 'Incorrect view')
    for mode in modes:
        path = folder(k, mode)
        pin = digest(path/(k+'.glb'))
        historical = mode in OLD
        if historical:
            require(pin == (PLAN[k]['styled'] if mode == 'prior' else TISSUE[k]['source']),
                    'Changed historical model')
        require(pin == read_json(path/'model.json')['sha256'], 'Changed model')
        commit = write and not historical
        record(path/'stage.age3d.at', files['stage'].read_bytes(), commit)
        views = {}
        for light in LIGHTS:
            cfg = scene(files, k, light, yaw)
            views[light] = run_view(exe, path, light, cfg, commit, replay)
            prior = read_json(folder(k, 'prior')/'capture.json')['views'][light]
            for key in ('world', 'backend', 'adapter'):
                require(views[light][key] == prior[key], 'Mismatched '+key)
            if mode in ('bare', 'styled', 'finish'):
                peer = folder(k, 'shape' if mode == 'bare' else 'matched')
                baseline = read_json(peer/'capture.json')['views'][light]['frames']
                for tag, frame in views[light]['frames'].items():
                    require(frame['mask'] == baseline[tag]['mask'], 'Silhouette changed '+tag)
        save(path/'capture.json', dict(renderer=digest(exe), model=pin, views=views), commit)
        print('AGE', k, mode, sum(len(v['frames']) for v in views.values()), flush=True)


if __name__ == '__main__':
    parser = ArgumentParser(description=__doc__)
    parser.add_argument('--step', choices=('all', 'build', 'capture'), default='all')
    parser.add_argument('--actor', choices=ACTORS)
    parser.add_argument('--modes', nargs='+', choices=MODES, default=MODES)
    action = parser.add_mutually_exclusive_group()
    action.add_argument('--write', action='store_true')
    action.add_argument('--replay', action='store_true')
    args = parser.parse_args()
    actors = [args.actor] if args.actor else ACTORS
    if args.step != 'capture':
        for actor in actors:
            build(actor, args.write)
    if args.step != 'build':
        for actor in actors:
            capture(actor, args.modes, args.write, args.replay)

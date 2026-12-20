"""Compose the tested lash follow with both hair variants, preserving the first study."""
from argparse import ArgumentParser
from pathlib import Path
from hashlib import sha256

import numpy as np

from bake import WORK
from face_v9_surface_review import record
from face_v10 import save
from face_v11 import signed, TARGETS
from face_v152_capture import source, run_view
from face_v152_runtime import seal, LIGHTS
from face_v153 import LAB, ACTORS, scene, old_groom, validate_prefix
from face_v153_lid_guard import bake as follow, BLINK
from mv_measure import read_json, digest
from nose_v5_mesh import parse, channel
from verify import require

MODES = ('bare', 'styled', 'control')


def verify(old, new):
    a, x = parse(old)
    b, y = parse(new)
    require(signed(old, targets=len(TARGETS))['material'] == signed(new, targets=len(TARGETS))['material']
            and a['animations'] == b['animations'] and a['meshes'] == b['meshes'], 'Changed rig or material')
    index = a['meshes'][0]['primitives'][0]['targets'][BLINK]['POSITION']
    changed = [i for i in range(len(a['accessors']))
               if not np.array_equal(channel(a, x, i), channel(b, y, i))]
    require(changed == [index], 'Expected only blink positions to move')


def build(work, k, write):
    root = work/LAB
    actor = root/'actors'/k
    shape, bare = [(actor/name/(k+'.glb')).read_bytes() for name in ('shape', 'bare')]
    final, offset = follow(shape, bare, k)
    require(digest(root/'contact-guard'/k/'v2'/(k+'.glb')) == sha256(final).hexdigest(),
            'Not the measured guard')
    for mode in MODES:
        before = (actor/mode/(k+'.glb')).read_bytes()
        after = final if mode == 'bare' else old_groom(before, final)
        if mode != 'bare':
            validate_prefix(final, after)
        verify(before, after)
        dest = root/'final'/k/mode
        record(dest/(k+'.glb'), after, write)
        save(dest/'model.json', dict(version='15.3', parent=sha256(before).hexdigest(),
             sha256=sha256(after).hexdigest(), bytes=len(after), max_lash_mm=offset), write)
    print(k, 'lash correction (mm)', offset, flush=True)


def capture(work, k, write, replay):
    root = work/LAB
    exe = seal(work)
    actor = root/'actors'/k
    files = source(work, k)
    yaw = read_json(actor/'shape.at')['yaw']
    for mode in MODES:
        dest = root/'final'/k/mode
        record(dest/'stage.age3d.at', files['stage'].read_bytes(), write)
        prior = read_json(actor/mode/'capture.json')
        build_meta = read_json(dest/'model.json')
        require(prior['model'] == build_meta['parent'] and digest(dest/(k+'.glb')) == build_meta['sha256'],
                'Inconsistent lash assembly')
        views = {}
        for light in LIGHTS:
            group = run_view(exe, dest, light, scene(files, k, light, yaw), write, replay)
            original = prior['views'][light]
            require(group['world'] == original['world'], 'Changed AGE scene')
            for tag, info in group['frames'].items():
                if tag != 'blink':
                    require(info == original['frames'][tag], 'Outside blink '+tag)
            views[light] = group
        save(dest/'capture.json', dict(renderer=digest(exe), model=build_meta['sha256'], views=views), write)
        print(k, mode, 'verified', flush=True)


if __name__ == '__main__':
    parser = ArgumentParser(description=__doc__)
    parser.add_argument('--work', type=Path, default=WORK)
    parser.add_argument('--step', choices=('build','capture','all'), default='all')
    flags = parser.add_mutually_exclusive_group()
    flags.add_argument('--write', action='store_true')
    flags.add_argument('--replay', action='store_true')
    args = parser.parse_args()
    if args.step != 'capture':
        for k in ACTORS:
            build(args.work.resolve(), k, args.write)
    if args.step != 'build':
        for k in ACTORS:
            capture(args.work.resolve(), k, args.write, args.replay)

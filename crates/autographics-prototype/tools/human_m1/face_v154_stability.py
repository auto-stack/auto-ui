"""V15.4 fixed-phase hair regression on the final V15.3 and both V15.4 styles."""
from argparse import ArgumentParser
from hashlib import sha256
from pathlib import Path
from shutil import copyfile
from tempfile import TemporaryDirectory

import numpy as np

from bake import WORK
from face_v9_surface_review import record
from face_v10 import save
from face_v11_runtime import face_rows
from face_v11_skin import read_texture
from face_v14_hair_review import COUNT, STEP, sweep
from face_v152_capture import source
from face_v153_stability import (RENDERER, SCENE, VIEWS, validate_report, fine_detail,
                                  tile_changes)
from mv_measure import digest, read_json, rgb
from nose_v5_mesh import channel, parse
from verify import require

LAB = 'face-v15-4-lab'
PRIOR = 'face-v15-3-lab'
STAGES = ('baseline', 'matched', 'styled')
PREVIOUS = 'b94c8420e25702e8d1da9172851fb8538b2a6fb9b62da842dc8e0e03a2be5dab'
PINS = dict(f1='951c4dda42c485b7d519fe0d4bf13e5d88dc9ef1270b735dea4f0d11f99dfb01',
            m1='a07f429e85d605f502d73ae906b084f5667072cc0109c1cfd1dbdadaea53d40c')


def inputs(work, k, mode):
    require(mode in STAGES+('finish',) and k in PINS, 'Unexpected input')
    exe = work/'face-v15-2-lab/runtime/age-asset.exe'
    prior = work/PRIOR
    require(digest(exe) == RENDERER and digest(prior/'stability/report.json') == PREVIOUS,
            'Changed renderer or V15.3 report')
    base = mode == 'baseline'
    folder = prior/'final'/k/'styled' if base else work/LAB/'actors'/k/mode
    files = source(work, k)
    rig = read_json(files['portrait'])
    rig['shots'] = [s for s in rig['shots'] if s['name'] in VIEWS]
    model = folder/(k+'.glb')
    path = folder/'capture.json'
    if base:
        require(digest(path) == PINS[k], 'Changed V15.3 final portrait')
    return exe, rig, files['stage'], model


def check_center(model, row):
    folder = model.parent
    main = read_json(folder/'capture.json')
    require(main['model'] == row['model'] == digest(model) and main['renderer'] == RENDERER,
            'Unpaired main shoot')
    for tag in VIEWS:
        frame = main['views']['studio']['frames'][tag]['png']
        require(frame == row['frames']['aa'][f'{tag}_{COUNT//2:02}']
                and frame == digest(folder/'studio'/(tag+'.png')), 'Main center differs from pan')


def render(exe, rig, stage, model, dest, k, sha, write):
    # Stage in a transient AGE project. Keep image bytes and receipts only.
    with TemporaryDirectory(dir=dest, prefix='glide-') as d:
        tmp = Path(d)
        copyfile(stage, tmp/stage.name)
        copyfile(model, tmp/model.name)
        require(digest(tmp/model.name) == sha, 'Input changed during staging')
        result = sweep(exe, tmp, k, rig, True, False)
        validate_report(result, k)
        paths = [Path('glide.json'), Path('glide.age3d.at')]
        for mode, frames in result['frames'].items():
            paths.extend(Path(mode)/(tag+'.png') for tag in frames)
            if write and not (dest/mode/'report.json').is_file():
                paths.append(Path(mode)/'report.json')
        for file in paths:
            record(dest/file, (tmp/file).read_bytes(), write)


def evaluate(work, k, mode, write=False, replay=False):
    exe, rig, stage, model = inputs(work, k, mode)
    dest = work/LAB/'stability'/k/mode
    if write:
        dest.mkdir(parents=True, exist_ok=True)
    receipt = dest/'receipt.json'
    sha = digest(model)
    if receipt.is_file():
        require(read_json(receipt)['model'] == sha, 'Input changed after the sweep')
    if replay or (write and not receipt.exists()):
        render(exe, rig, stage, model, dest, k, sha, write)
    capture = sweep(exe, dest, k, rig, False, False)
    validate_report(capture, k)
    devices = set()
    for sampling in capture['frames']:
        log = read_json(dest/sampling/'report.json')
        require(all(s['file'] == s['name']+'.png' and s['subjects'][k] > 0 and
                    not s['inspection']['failures'] for s in log['shots']), 'Invalid subject')
        devices.add((log['adapter'], log['backend']))
    require(len(devices) == 1, 'AA device drift')
    adapter, backend = devices.pop()
    for view in VIEWS:
        center = rgb(dest/'aa'/f'{view}_{COUNT//2:02}.png')
        for name, region in capture['windows'].items():
            if (name in ('edge', 'part')) == (view == 'front'):
                a, b, c, d = region['box']
                region['fine_sd'] = fine_detail(center[b:d, a:c])
    if mode == 'baseline':
        old = read_json(work/PRIOR/'stability/report.json')['actors'][k]['styled']
        require(capture['frames'] == old['frames'], 'V15.3 neutral micro-pan changed after blink revision')
    data = dict(model=sha, actor=k, name=mode, renderer=RENDERER, stage=digest(stage),
                adapter=adapter, backend=backend, **capture)
    if (model.parent/'capture.json').exists():
        check_center(model, data)
    save(receipt, data, write)
    print(k, mode, {n: round(r['rmse'], 3) for n, r in data['windows'].items()}, flush=True)
    return data


def paired_heads(work, k, sweeps):
    """Same geometry across V15.4 variants, each with its own verified head material."""
    root = work/LAB/'actors'/k
    report = {}
    reference = None
    for name, head in (('matched', 'shape'), ('styled', 'bare')):
        model = root/name/(k+'.glb')
        base = root/head/(k+'.glb')
        require(digest(model) == sweeps[name]['model'], 'Changed groom after sweep')
        styled, bare = model.read_bytes(), base.read_bytes()
        face_rows(bare, styled)
        doc, buf = parse(styled)
        src, data = parse(bare)
        require(all(src[field] == doc[field] for field in ('materials', 'textures')),
                'Head material metadata changed during grooming')
        changed = [tile_changes(read_texture(src, data, i), read_texture(doc, buf, i), i)
                   for i in range(3)]
        # Keep both face and hair geometry, skinning, UVs and morph streams
        # identical when judging texture response in the final pair.
        prim = doc['meshes'][0]['primitives'][0]
        ids = [v for key, v in prim['attributes'].items() if key != 'COLOR_0']
        ids += [prim['indices']] + [v for target in prim['targets'] for v in target.values()]
        signature = sha256()
        for index in ids:
            signature.update(channel(doc, buf, index).tobytes())
        sha = signature.hexdigest()
        if reference is None:
            reference = sha
        require(reference == sha, 'Matched and styled geometry drift')
        report[name] = dict(head=head, head_sha256=digest(base),
                            geometry_sha256=sha, changed_texels=changed)
    return report


def aggregate(work, rows):
    devices = set()
    checks = {}
    for k in SCENE:
        group = rows[k]
        require(set(group) == set(STAGES) and len({d['model'] for d in group.values()}) == 3,
                'Missing or duplicate variants')
        for mode, row in group.items():
            require(row['actor'] == k and row['name'] == mode and row['renderer'] == RENDERER,
                    'Unpaired movie')
            validate_report(row, k)
            check_center(inputs(work, k, mode)[-1], row)
            devices.add((row['adapter'], row['backend'], row['stage']))
        checks[k] = paired_heads(work, k, group)
    require(len(devices) == 1, 'Device or lighting drift')
    return dict(version='15.4', previous_sha256=PREVIOUS, actors=rows, head_checks=checks,
                count=COUNT, step_px=STEP, total=len(rows)*len(STAGES)*COUNT*len(VIEWS)*2,
                protocol='V15.3 final styled, V15.4 matched and V15.4 styled. Fixed V14 windows, '
                'front and side neutral micro-pans. Jitter is the RMSE of successive native '
                'minus SSAA2 residuals. Fine SD measures detail in the center SSAA2 frame. '
                'Matched and styled share geometry. Their head and hair materials can both differ.')


def run(work, stage=None, write=False, replay=False):
    work = work.resolve()
    if stage:
        for k in SCENE:
            evaluate(work, k, stage, write, replay)
        return
    rows = {k: {mode: evaluate(work, k, mode, write, replay) for mode in STAGES} for k in SCENE}
    result = aggregate(work, rows)
    save(work/LAB/'stability/report.json', result, write)
    return result


if __name__ == '__main__':
    parser = ArgumentParser(description=__doc__)
    parser.add_argument('--work', type=Path, default=WORK)
    parser.add_argument('--stage', choices=STAGES)
    flags = parser.add_mutually_exclusive_group()
    flags.add_argument('--write', action='store_true')
    flags.add_argument('--replay', action='store_true')
    run(**vars(parser.parse_args()))

"""V15.5 fixed-phase hair regression against V15.4 styled on the frozen AGE renderer."""
from argparse import ArgumentParser
from hashlib import sha256
from pathlib import Path

from bake import WORK
from face_v10 import save
from face_v11_runtime import face_rows
from face_v11_skin import read_texture
from face_v12_runtime import atlas
from face_v154_stability import check_center, render
from face_v14_hair_review import COUNT, STEP, sweep
from face_v152_capture import source
from face_v153_stability import (RENDERER, SCENE, VIEWS, validate_report, fine_detail,
                                  tile_changes)
from mv_measure import digest, read_json, rgb
from nose_v5_mesh import channel, parse
from verify import require

LAB = 'face-v15-5-lab'
PRIOR = 'face-v15-4-lab'
STAGES = ('baseline', 'matched', 'styled')
PREVIOUS = '567f8065783a82d9171322c836ff2469a46d10931ab5930a667f6cbd3ce284a2'
PINS = dict(f1='0835af4ca4720af304a5fa80c7c0537e12bfb78da74daa7f9364263e1c799c32',
            m1='5e4f815babcd500f38582111cd84979308969326ac9f6bfe57416ff58592dd98')


def inputs(work, k, mode):
    require(mode in STAGES and k in PINS, 'Unexpected input')
    exe = work/'face-v15-2-lab/runtime/age-asset.exe'
    prior = work/PRIOR
    require(digest(exe) == RENDERER and digest(prior/'stability/report.json') == PREVIOUS,
            'Changed renderer or V15.4 report')
    base = mode == 'baseline'
    folder = prior/'actors'/k/'styled' if base else work/LAB/'actors'/k/mode
    files = source(work, k)
    rig = read_json(files['portrait'])
    rig['shots'] = [s for s in rig['shots'] if s['name'] in VIEWS]
    model = folder/(k+'.glb')
    path = folder/'capture.json'
    if base:
        require(digest(path) == PINS[k], 'Changed V15.4 styled portrait')
    require(read_json(path)['model'] == digest(model), 'Mismatched actor capture')
    require(digest(files['stage']) == digest(folder/'stage.age3d.at'), 'Stage drift')
    return exe, rig, files['stage'], model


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
        require(capture['frames'] == old['frames'], 'Changed V15.4 neutral micro-pan')
    data = dict(model=sha, actor=k, name=mode, renderer=RENDERER, stage=digest(stage),
                adapter=adapter, backend=backend, **capture)
    check_center(model, data)
    save(receipt, data, write)
    print(k, mode, {n: round(r['rmse'], 3) for n, r in data['windows'].items()}, flush=True)
    return data


def stream_hash(doc, buf):
    """All vertex streams including tint, the index buffer, skin and animation data."""
    hasher = sha256()
    for i in range(len(doc['accessors'])):
        hasher.update(channel(doc, buf, i).tobytes())
    return hasher.hexdigest()


def paired_heads(work, k, sweeps):
    """Require two identical complete meshes on one head with only hair texels changed."""
    root = work/LAB/'actors'/k
    base = root/'bare'/(k+'.glb')
    bare = base.read_bytes()
    pin = sha256(bare).hexdigest()
    require(pin == read_json(base.with_name('model.json'))['sha256'], 'Unpaired bare head')
    src, data = parse(bare)
    previous = work/PRIOR/'actors'/k/'styled'/(k+'.glb')
    require(digest(previous) == sweeps['baseline']['model'], 'Unpaired reference')
    prior_maps = atlas(previous.read_bytes())
    report = {}
    for name in ('matched', 'styled'):
        out = (root/name/(k+'.glb')).read_bytes()
        require(sha256(out).hexdigest() == sweeps[name]['model'], 'Changed groom after sweep')
        face_rows(bare, out)
        doc, buf = parse(out)
        for field in ('nodes', 'skins', 'materials', 'textures'):
            require(src[field] == doc[field], 'Altered head '+field)
        changed = [tile_changes(read_texture(src, data, i), read_texture(doc, buf, i), i)
                   for i in range(3)]
        require(changed[0] > 0 and changed[2] > 0 and changed[1] == 0, 'Missing hair swatch')
        maps = atlas(out)
        if name == 'matched':
            require(maps == prior_maps, 'Changed V15.4 styled atlas')
        else:
            require([a == b for a, b in zip(maps, prior_maps)] == [False, True, False],
                    'Expected distinct pigment and optical maps only')
        report[name] = dict(head='bare', head_sha256=pin, geometry_sha256=stream_hash(doc, buf),
                            changed_texels=changed)
        del out, doc, buf
    require(report['matched']['geometry_sha256'] == report['styled']['geometry_sha256'],
            'Matched and styled vertex, skin or animation drift')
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
    return dict(version='15.5', previous_sha256=PREVIOUS, actors=rows, head_checks=checks,
                count=COUNT, step_px=STEP, total=len(rows)*len(STAGES)*COUNT*len(VIEWS)*2,
                protocol='V15.4 styled, V15.5 matched and V15.5 styled. Fixed V14 windows, '
                'front and side neutral micro-pans. Jitter is the RMSE of successive native '
                'minus SSAA2 residuals. Fine SD measures detail in the center SSAA2 frame. '
                'Matched and styled share the full head and geometry. Only hair optics and pigment differ.')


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

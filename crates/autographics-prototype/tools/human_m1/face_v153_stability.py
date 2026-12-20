"""V15.3 micro-pan regression. Fixed V14 cameras, windows and sample phases."""
from argparse import ArgumentParser
import json
from pathlib import Path
from shutil import copyfile
from tempfile import TemporaryDirectory

import numpy as np
from scipy.ndimage import gaussian_filter

from bake import WORK
from face_v9_surface_review import record
from face_v10 import save
from face_v10_hair import TILE
from face_v11_runtime import face_rows
from face_v11_skin import read_texture
from face_v14_hair_review import COUNT, STEP, WINDOWS, sweep
from face_v152_capture import source
from mv_measure import digest, read_json, rgb
from nose_v5_mesh import parse
from verify import require

LAB = 'face-v15-3-lab'
BEFORE = 'face-v15-2-lab'
STAGES = ('baseline', 'control', 'styled')
VIEWS = ('front', 'side')
RENDERER = '773c9556012ef21f66b254dee3bbb966b746bde0c75e09a877cfaff800041094'
PREVIOUS = '028f3f2e1e80ee7ed6152030eb93a720c5411e53bb2d890ee558d28cabcb0d8b'
SCENE = {'f1': '85f262045233517b8fcd3808124468e9ce7c7e6f9371f17ab7896719de313a96',
         'm1': '933f917df12c4d807cfb69b5460e8bccd1f1987d811d58953a5a4ec7fa0841b0'}


def inputs(work, actor, name):
    require(name in STAGES and actor in SCENE, 'Invalid actor or comparison')
    old = work/BEFORE
    exe = old/'runtime/age-asset.exe'
    require(digest(exe) == RENDERER and digest(old/'report.json') == PREVIOUS, 'Unregistered AGE or input')
    files = source(work, actor)
    rig = read_json(files['portrait'])
    rig['shots'] = [s for s in rig['shots'] if s['name'] in VIEWS]
    if name == 'baseline':
        path = old/'actors'/actor/'hair152'/(actor+'.glb')
        prior = read_json(old/'report.json')['actors'][actor]['stages']['hair152']
        require(digest(path) == prior['model'], 'Changed V15.2 model')
    else:
        path = work/LAB/'actors'/actor/name/(actor+'.glb')
        require(digest(path) == read_json(path.with_name('model.json'))['sha256'], 'Changed V15.3 model')
    return exe, rig, files['stage'], path


def validate_report(capture, actor):
    tags = {f'{view}_{i:02}' for view in VIEWS for i in range(COUNT)}
    require(capture['scene'] == SCENE[actor] and set(capture['frames']) == {'native', 'aa'},
            'Motion phase, camera or sampling mode changed')
    for frames in capture['frames'].values():
        require(set(frames) == tags and len(set(frames.values())) == len(tags),
                'Missing or duplicate phase')
    require(set(capture['windows']) == set(WINDOWS[actor]), 'Missing ROI')
    for key, box in WINDOWS[actor].items():
        require(capture['windows'][key]['box'] == box, 'Moved comparison window')


def fine_detail(frame):
    # Secondary safeguard. Reduced temporal residual alone may just mean less texture.
    y = frame.astype(np.float64) @ [.2126, .7152, .0722]
    fine = gaussian_filter(y, .52) - gaussian_filter(y, 2.1)
    return float(fine.std())


def tile_changes(old, new, index):
    """Only the reserved V10 pigment and optical rectangle may differ."""
    size = (1024, 256, 2048)[index]
    require(old.shape == new.shape == (size, size, 4), 'Unexpected atlas layout')
    diff = np.any(old != new, axis=2)
    count = int(diff.sum())
    if index != 1:
        left, top, right, bottom = [v*size//2048 for v in TILE]
        diff[top:bottom, left:right] = False
    require(not diff.any(), 'Pixels outside the hair tile changed')
    return count


def paired_heads(work, actor, sweeps):
    """The fixed-face comparison includes the actual morph, animation and skin rows."""
    paths = work/LAB/'actors'/actor
    base = paths/'bare'/(actor+'.glb')
    require(digest(base) == read_json(base.with_name('model.json'))['sha256'], 'Changed bare mesh')
    bare = base.read_bytes()
    src, buffer = parse(bare)
    changes = {}
    for stage in ('control', 'styled'):
        path = paths/stage/(actor+'.glb')
        require(digest(path) == sweeps[stage]['model'], 'Unpaired sweep input')
        variant = path.read_bytes()
        face_rows(bare, variant)
        doc, data = parse(variant)
        require(all(src[field] == doc[field] for field in ('materials', 'textures')),
                'Changed material configuration')
        changes[stage] = [tile_changes(read_texture(src, buffer, i), read_texture(doc, data, i), i)
                          for i in range(3)]
        del variant, data
    return dict(bare_sha256=digest(base), changed_texels=changes)


def evaluate(work, actor, name, write=False, replay=False):
    exe, rig, stage, model = inputs(work, actor, name)
    dest = work/LAB/'stability'/actor/name
    if write:
        dest.mkdir(parents=True, exist_ok=True)
    receipt = dest/'receipt.json'
    sha = digest(model)
    if receipt.is_file():
        require(read_json(receipt)['model'] == sha, 'Model changed after the sweep')
    # Keep only the scene, frames and reports. The original GLB remains the sole
    # persistent copy, staged in a temporary directory for AGE project loading.
    if replay or (write and not receipt.exists()):
        with TemporaryDirectory(dir=dest, prefix='glide-') as d:
            temp = Path(d)
            copyfile(stage, temp/stage.name)
            copyfile(model, temp/model.name)
            require(digest(temp/model.name) == sha, 'Unstable model source')
            fresh = sweep(exe, temp, actor, rig, True, False)
            validate_report(fresh, actor)
            for filename in ('glide.json', 'glide.age3d.at'):
                record(dest/filename, (temp/filename).read_bytes(), write)
            for mode, frames in fresh['frames'].items():
                for tag in frames:
                    path = Path(mode)/(tag+'.png')
                    record(dest/path, (temp/path).read_bytes(), write)
                if write and not receipt.exists():
                    path = Path(mode)/'report.json'
                    record(dest/path, (temp/path).read_bytes(), True)
    capture = sweep(exe, dest, actor, rig, False, False)
    validate_report(capture, actor)
    devices = []
    for mode in capture['frames']:
        info = read_json(dest/mode/'report.json')
        require(all(s['file'] == s['name']+'.png' and s['subjects'][actor] > 0 and
                    not s['inspection']['failures'] for s in info['shots']), 'Invalid subject')
        devices.append((info['adapter'], info['backend']))
    require(len(set(devices)) == 1, 'Device changed between AA modes')
    for view in VIEWS:
        center = rgb(dest/'aa'/f'{view}_{COUNT//2:02}.png')
        for label, region in capture['windows'].items():
            if (label in ('edge', 'part')) == (view == 'front'):
                x0, y0, x1, y1 = region['box']
                region['fine_sd'] = fine_detail(center[y0:y1, x0:x1])
    if name == 'baseline':
        old = work/BEFORE/'actors'/actor/'hair152/studio/front.png'
        require(digest(old) == capture['frames']['aa'][f'front_{COUNT//2:02}'],
                'Center frame mismatch against V15.2')
    # The main archive may be rendering in parallel. Cross-check both
    # neutral center views as soon as its immutable receipt exists.
    slot = 'prior' if name == 'baseline' else name
    reference = work/LAB/'actors'/actor/slot/'capture.json'
    if reference.is_file():
        main = read_json(reference)
        require(main['renderer'] == RENDERER and main['model'] == sha and
                all(main['views']['studio']['frames'][v]['png'] ==
                    capture['frames']['aa'][f'{v}_{COUNT//2:02}'] for v in VIEWS),
                'Center frame mismatch against the main portrait session')
    data = dict(model=sha, actor=actor, name=name, renderer=RENDERER, stage=digest(stage),
                adapter=devices[0][0], backend=devices[0][1], **capture)
    save(receipt, data, write)
    print(actor, name, {k: round(v['rmse'], 3) for k, v in data['windows'].items()}, flush=True)
    return data


def aggregate(rows):
    require(set(rows) == set(SCENE), 'Missing actor')
    for actor, group in rows.items():
        require(set(group) == set(STAGES), 'Expected old, new-face control and new hair')
        require(len({row['model'] for row in group.values()}) == 3, 'Duplicate model')
        require(len({(r['scene'], r['stage'], r['renderer'], r['adapter'], r['backend'])
                     for r in group.values()}) == 1, 'Comparison setup drift')
        for name, row in group.items():
            require(row['actor'] == actor and row['name'] == name, 'Incorrect actor or mode')
            validate_report(row, actor)
    return dict(version='15.3', previous_sha256=PREVIOUS, actors=rows, count=COUNT,
                step_px=STEP, total=len(rows)*len(STAGES)*COUNT*len(VIEWS)*2,
                protocol='V14 fixed front and side 13-phase micro-pans. Static geometry. 8-bit luma. '
                'Jitter is the RMSE of successive native minus SSAA2 residuals. '
                'Fine SD uses the center SSAA2 image. Compare local contrast and the raw frames.')


def run(work, stage=None, write=False, replay=False):
    work = work.resolve()
    root = work/LAB/'stability'
    if stage:
        for k in SCENE:
            evaluate(work, k, stage, write, replay)
        return
    rows = {k: {s: evaluate(work, k, s, write, replay) for s in STAGES} for k in SCENE}
    report = aggregate(rows)
    report['head_checks'] = {k: paired_heads(work, k, rows[k]) for k in SCENE}
    save(root/'report.json', report, write)
    template = Path(__file__).with_suffix('.html').read_text(encoding='utf8')
    data = json.dumps(report, allow_nan=False, separators=(',', ':')).replace('<', r'\u003c')
    record(root/'index.html', template.replace('@@DATA@@', data).encode(), write)


if __name__ == '__main__':
    parser = ArgumentParser(description=__doc__)
    parser.add_argument('--work', type=Path, default=WORK)
    parser.add_argument('--stage', choices=STAGES)
    flags = parser.add_mutually_exclusive_group()
    flags.add_argument('--write', action='store_true')
    flags.add_argument('--replay', action='store_true')
    run(**vars(parser.parse_args()))

"""Paired AGE captures with fixed V14 cameras and four lighting environments."""
from argparse import ArgumentParser
from pathlib import Path
from tempfile import TemporaryDirectory

from bake import WORK, call, atom
from face_v9_surface_review import record
from face_v10 import save
from face_v152_runtime import LAB, LIGHTS, PLAN, seal
from mv_measure import digest, read_json
from verify import require

SPEC = read_json(PLAN)
FULL = ('front', 'angle35', 'angle60', 'profile', 'blink', 'smile', 'gaze', 'portrait')
STEPS = ('baseline', 'pigment', 'relief', 'film', 'eyes', 'final', 'hair14', 'hair152')


def source(work, k):
    folder = work/'face-v14-lab/actors'/k
    bare = folder/'bare'
    files = {name: folder/name/(k+'.glb') for name in ('bare', 'styled')}
    files.update(stage=bare/'stage.age3d.at', measurement=folder/'measurement.json')
    for name in ('portrait', 'sun_left', 'sun_right', 'sun_grazing'):
        files[name] = bare/(name+'.json')
    require({name: digest(path) for name, path in files.items()} == SPEC['base'][k], 'Changed V14 inputs')
    require(digest(work/'face-v9-lab/surface/refs/adult-face.png') == SPEC['reference'], 'Plate changed')
    return files


def rig(files, light, shots):
    scene = read_json(files['portrait'])
    if light != 'studio':
        scene['environment'] = read_json(files['sun_'+light])['environment']
    cameras = {r['name']: r for r in scene['shots']}
    scene['shots'] = [cameras[s] for s in shots]
    require(scene['width'] == scene['height'] == 1024 and scene['shots'][0]['time'] == 0.,
            'Invalid portrait rig')
    return scene


def run_view(exe, folder, light, scene, write, replay):
    name = light+'.age3d.at'
    dest = folder/light
    if write and not (folder/name).is_file():
        atom(exe, folder, light, scene)
    require(read_json(folder/(light+'.json')) == scene, 'Changed camera')
    def capture(out):
        return call(exe, folder, 'check', name, out, '--ssaa', 2, '--masks', 'subjects')
    if write and not (dest/'report.json').exists():
        capture(dest)
    def audit(out):
        info = read_json(out/'report.json')
        require(info['passed'] and info['ssaa'] == 2 and info['size'] == [1024, 1024] and
                len(info['shots']) == len(scene['shots']), 'Incomplete capture')
        frames = {}
        for actual, shot in zip(info['shots'], scene['shots']):
            subject, = shot['subjects']
            tag = shot['name']
            require(actual['name'] == tag and actual['file'] == tag+'.png'
                    and actual['subjects'][subject] > 0 and not actual['inspection']['failures'],
                    'Missing subject '+tag)
            frames[tag] = dict(png=digest(out/actual['file']), mask=digest(out/actual['subject_masks'][subject]))
        return dict(frames=frames, world=digest(folder/name), backend=info['backend'], adapter=info['adapter'])
    data = audit(dest)
    if replay:
        with TemporaryDirectory(dir=folder) as tmp:
            out = Path(tmp)/'frames'
            capture(out)
            require(audit(out) == data, 'Replay mismatch '+str(dest))
    return data


def shoot(exe, files, folder, k, blob, step, write, replay, *, lights=LIGHTS):
    record(folder/(k+'.glb'), blob, write)
    record(folder/'stage.age3d.at', files['stage'].read_bytes(), write)
    views = {}
    for light in lights:
        shots = (FULL if light == 'studio' else FULL[:2]) if step in (
            'baseline', 'final', 'hair14', 'hair152') else ('front',)
        views[light] = run_view(exe, folder, light, rig(files, light, shots), write, replay)
    print(k, step, len(lights), flush=True)
    return views


def baseline(work, k, write, replay):
    files = source(work, k)
    exe = seal(work)
    root = work/LAB/'actors'/k
    for step, mode in [('baseline', 'bare'), ('hair14', 'styled')]:
        views = shoot(exe, files, root/step, k, files[mode].read_bytes(), step, write, replay)
        checks = {tag: digest(files[mode].parent/'frames'/(tag+'.png')) == info['png']
                  for tag, info in views['studio']['frames'].items()}
        print('V14 native PNG match', checks, flush=True)
        save(root/step/'capture.json', dict(views=views, legacy_png_equal=checks), write)


def audit(before, after, channels):
    """No changes to mesh topology, positions, deformers, UVs or eye direction."""
    import numpy as np
    from face_v12_runtime import atlas
    from nose_v5_mesh import parse, channel
    d, buf = parse(before)
    doc, data = parse(after)
    pr = d['meshes'][0]['primitives'][0]
    require(d['meshes'] == doc['meshes'] and d['animations'] == doc['animations']
            and d['nodes'] == doc['nodes'] and d.get('skins') == doc.get('skins')
            and len(d['accessors']) == len(doc['accessors']), 'Rig changed')
    normals = {pr['attributes']['NORMAL'], *(a['NORMAL'] for a in pr['targets'])}
    allowed = set(normals) if 'relief' in channels else set()
    if 'pigment' in channels:
        allowed.add(pr['attributes']['COLOR_0'])
    changed = []
    for idx in range(len(d['accessors'])):
        v, w = channel(d, buf, idx), channel(doc, data, idx)
        if np.array_equal(v, w):
            continue
        require(idx in allowed and v.shape == w.shape and np.isfinite(w).all(), 'Changed protected stream')
        changed.append(idx)
    a, b = atlas(before), atlas(after)
    require((a[0] != b[0]) == bool({'film', 'eyes'} & set(channels)) and a[1] == b[1]
            and (a[2] != b[2]) == ('pigment' in channels), 'Unexpected texture change')
    require(('relief' in channels) == (pr['attributes']['NORMAL'] in changed) and
            ('pigment' in channels) == (pr['attributes']['COLOR_0'] in changed), 'Inactive controls')
    return dict(targets=len(pr['targets']), changed=changed, textures=b, bytes=len(after),
                delta_bytes=len(after)-len(before))


def run_actor(work, k, write, replay, selected=STEPS):
    from face_v152 import bake, CHANNELS
    files = source(work, k)
    exe = seal(work)
    root = work/LAB/'actors'/k
    if 'baseline' in selected or 'hair14' in selected:
        baseline(work, k, write, replay)
    for step in selected:
        if step in ('baseline', 'hair14'):
            continue
        styled = step == 'hair152'
        base = files['styled' if styled else 'bare'].read_bytes()
        channels = CHANNELS if step in ('final', 'hair152') else (step,)
        blob, stats = bake(base, k, channels=channels)
        check = audit(base, blob, channels)
        views = shoot(exe, files, root/step, k, blob, step, write, replay)
        ref = read_json(root/('hair14' if styled else 'baseline')/'capture.json')['views']
        for light, group in views.items():
            for tag, item in group['frames'].items():
                require(item['mask'] == ref[light]['frames'][tag]['mask'], 'Moved silhouette '+tag)
        save(root/step/'capture.json', dict(views=views, stats=stats, audit=check,
             model=digest(root/step/(k+'.glb'))), write)
        del blob, base


if __name__ == '__main__':
    cli = ArgumentParser(description=__doc__)
    cli.add_argument('--work', type=Path, default=WORK)
    cli.add_argument('--actor', choices=SPEC['base'])
    cli.add_argument('--steps', choices=STEPS, nargs='+', default=STEPS)
    flags = cli.add_mutually_exclusive_group()
    flags.add_argument('--write', action='store_true')
    flags.add_argument('--replay', action='store_true')
    args = cli.parse_args()
    for key in ([args.actor] if args.actor else SPEC['base']):
        run_actor(args.work.resolve(), key, args.write, args.replay, args.steps)

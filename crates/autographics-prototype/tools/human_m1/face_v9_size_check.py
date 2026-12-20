"""Rebuild, render and size a V8-compatible full/medium GLB pair in AGE.

First make one base set per actor, then use --source and a fresh --out
directory for any compatible variant. The base .af9 is charged once per
actor and resolution. Full and reduced are explicit alternatives, not runtime
distance switches. The archive contains no copy of the AGE executable.
"""
from argparse import ArgumentParser
from hashlib import sha256
from pathlib import Path
import shutil
import zlib

import numpy as np

from bake import WORK, call, write_json
from face_v6_views import KEYS, pair
from face_v8_whole import ANGLES, SIDE
from face_v9_size import pack, unpack, require
from face_v9_size_lod import lod
from mv_measure import digest, read_json, rgb
from nose_v5_mesh import parse, channel


def describe(blob):
    doc, buf = parse(blob)
    prim = doc["meshes"][0]["primitives"][0]
    streams = [channel(doc, buf, i) for target in prim["targets"] for i in target.values()]
    return dict(bytes=len(blob), sha256=sha256(blob).hexdigest(),
                deflate=len(zlib.compress(blob, 6)),
                embedded_texture_bytes=sum(doc['bufferViews'][p['bufferView']]['byteLength']
                                           for p in doc['images']),
                morph_rows=sum(len(x) for x in streams),
                populated_rows=sum(int((x.view('u1') != 0).any(1).sum()) for x in streams))


def save(path, data):
    with path.open('xb') as fp:
        fp.write(data)


def capture(exe, scene, key, actor, folder, blob, baseline=None):
    folder.mkdir()
    for name in (key+'_whole.age3d.at', 'stage.age3d.at'):
        shutil.copyfile(scene/name, folder/name)
    save(folder/(key+'.glb'), blob)
    shots = folder/'shots'
    args = ['check', key+'_whole.age3d.at', shots, '--ssaa', '2']
    if baseline:
        args.extend(['--baseline', baseline])
    report = call(exe, folder, *args)
    require(report['passed'] and report['size'] == [SIDE]*2 and report['ssaa'] == 2
            and [s['name'] for s in report['shots']] == list(ANGLES), 'Wrong AGE views')
    for frame in report['shots']:
        require(frame['subjects'][actor] and not frame['inspection']['failures'], 'Bad frame')
        if baseline:
            require(frame['inspection']['baseline_mae'] == 0, 'Lossless replay failed')
    return report


def difference(full, low):
    out = {}
    for name in ANGLES:
        path = name+'.png'
        a, b = rgb(full/path), rgb(low/path)
        d = np.abs(a.astype(float)-b)
        out[name] = dict(mae_rgb_255=float(d.mean()),
                         fraction_over_8=float((d.max(2)>8).mean()),
                         full_sha256=digest(full/path), lod_sha256=digest(low/path))
    return out


def run(review, exe, dest, key, source, bases):
    actor, scene = pair(review, key, True)
    original = scene/(key+'.glb')
    blob = (source or original).read_bytes()
    require(digest(exe) == read_json(review/'report.json')['renderer_sha256'],
            'Expected the same AGE executable used for the V8 baseline')
    dest.mkdir(parents=True)
    reduced, geo = lod(blob, key, review)
    print('LOD', key, geo['vertices'], geo['triangles'], geo['contacts'], flush=True)
    if source:
        capture(exe, scene, key, actor, dest/'direct', blob)
        before = dest/'direct'/'shots'
    else:
        before = review/'whole'/'after'/key
    result = dict(key=key, actor=actor, variant=bool(source), geometry=geo,
                  scene_sha256=digest(scene/(key+'_whole.age3d.at')), exe_sha256=digest(exe),
                  levels={})
    for level, data in [('full', blob), ('lod', reduced)]:
        info = describe(data)
        base = None
        if source:
            template = (bases/key/(level+'.af9')).read_bytes()
            base = unpack(template)
            require(sha256(base).hexdigest() == read_json(bases/key/'size.json')['levels'][level]['sha256'],
                    'Unexpected base')
            info['standalone_bytes'] = len(pack(data))
            info['base_sha256'] = sha256(base).hexdigest()
            info['base_bytes'] = len(template)
        packet = dest/(level+'.af9')
        save(packet, pack(data, base))
        decoded = unpack(packet.read_bytes(), base)
        require(decoded == data, 'Reconstructed GLB mismatch')
        measured = capture(exe, scene, key, actor, dest/level, decoded,
                           before if level == 'full' else None)
        info.update(af9_bytes=packet.stat().st_size, af9_sha256=digest(packet),
                    decoded_exact=True, texture_bytes_with_mips=measured['stats']['model_texture_bytes'],
                    triangles=measured['stats']['unique_triangles']-12,
                    vertices=measured['stats']['skin_vertices'])
        prefix = 'full_' if level == 'full' else ''
        require(info['triangles'] == geo[prefix+'triangles'] and
                info['vertices'] == geo[prefix+'vertices'], 'Loaded wrong level')
        result['levels'][level] = info
        print(key, level, info, flush=True)
    result.update(adapter=measured['adapter'], backend=measured['backend'],
                  replay_max_mae=0., lod_comparison=difference(dest/'full/shots', dest/'lod/shots'))
    write_json(dest/'size.json', result)
    print(key, 'LOD RGB MAE', {n:round(v['mae_rgb_255'], 4)
                              for n, v in result['lod_comparison'].items()}, flush=True)


if __name__ == '__main__':
    cli = ArgumentParser(description=__doc__)
    default = WORK/'face-v9-lab/size'
    cli.add_argument('--key', choices=KEYS, required=True)
    cli.add_argument('--source', type=Path, help='Optional variant GLB, otherwise make template')
    cli.add_argument('--review', type=Path, default=WORK/'face-v8-review')
    cli.add_argument('--bases', type=Path, default=default/'base')
    cli.add_argument('--out', type=Path, help='Fresh directory for this run')
    cli.add_argument('--exe', type=Path, default=WORK/'nose-v4-work/age-asset.exe')
    args = cli.parse_args()
    out = args.out or default/('fit' if args.source else 'base')/args.key
    run(args.review.resolve(), args.exe.resolve(), out.resolve(), args.key, args.source, args.bases)

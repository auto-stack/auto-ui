"""Predeclared independent AST-Face AU0 experiment. Research only, never import into baking."""
from argparse import ArgumentParser
from concurrent.futures import ThreadPoolExecutor
from hashlib import sha256
from itertools import combinations
from pathlib import Path
from zipfile import ZipFile

import numpy as np

from bake import WORK
from face_v6_donors import CENTRAL_TIP, GROUPS, SCALE
from face_v8_calibration import raster
from face_v10 import save
from face_v10_blind_data import acquire, decode, protocol
from face_v12_real import actor_mesh
from mv_measure import digest, read_json
from verify import require

HERE = Path(__file__).parent
ROOT = WORK / 'face-v12-lab' / 'real'
SPEC = HERE / 'face_v12_real.at'
PIN = '082782c771aff34ed2e57c270877fd49872be2a60a658a54f973a8fd23489a6c'
ACTORS = ('f1', 'm1')
VERSIONS = ('v11', 'v12')


def plan():
    require(sha256(SPEC.read_bytes().replace(b'\r\n', b'\n')).hexdigest() == PIN, 'Plan changed')
    cfg, old = read_json(SPEC), protocol()
    repeat = read_json(HERE / 'face_v10_blind_confirm.at')['test']
    excluded = set(GROUPS['train'] + GROUPS['test']) | set(old['blind']) | set(repeat)
    pool = {f'ast{i:03d}' for i in range(5, 99)} - excluded
    order = sorted(pool, key=lambda k: sha256(('AGE/AST/V12/1/' + k).encode('ascii')).digest())
    require(len(pool) == 32 and order[:16] == cfg['test'] and cfg['source'] == old['source'],
            'Prior identity exposure or unstable ordering')
    return cfg


def actor_file(version, key):
    return WORK / f'face-{version}-lab/actors/{key}/bare/{key}.glb'


def freeze(write=False):
    cfg = plan()
    require(all(digest(actor_file('v11', a)) == cfg['v11'][a] for a in ACTORS), 'V11 changed')
    if write:
        require(not (ROOT / 'data').exists(), 'Protocol cannot be frozen after acquisition')
    files = ('face_v12_real.py', 'face_v12_real_eval.py', 'face_v8_calibration.py', 'face_v10_motion.py',
             'face_v10_blind_data.py', 'face_v6_donors.py', 'face_v10_blind_confirm.at')
    save(ROOT / 'lock.json', dict(plan=PIN, test=cfg['test'], code={k: digest(HERE / k) for k in files}), write)
    return cfg


def entries():
    cfg, src = freeze(), protocol()
    tail = WORK / 'nose-unseen/public.last'
    require(digest(tail) == src['directory_sha256'], 'Changed pinned OSF directory')
    with ZipFile(tail) as archive:
        rows = sorted(archive.infolist(), key=lambda it: it.header_offset)
    offsets = {a.filename: (a, b.header_offset) for a, b in zip(rows, rows[1:])}
    start = src['archive_bytes'] - tail.stat().st_size
    out = {}
    for key in cfg['test']:
        name = f'ASTFace_Public/{key}/Standardized Meshes/{key}_au0.obj'
        info, end = offsets[name]
        require(500000 < end - info.header_offset < 800000 and info.compress_type == 8
                and info.file_size < 2500000, 'Bad ZIP member')
        out[key] = dict(name=name, lo=start+info.header_offset, hi=start+end-1,
                        compressed=info.compress_size, size=info.file_size, crc=info.CRC)
    return out


def collection(fetch=False):
    """Cache and validate compressed ZIP members; no model statistics here."""
    rows = entries()
    cache = ROOT / 'data'
    if fetch:
        cache.mkdir(exist_ok=True)
    src = protocol()

    def check(key):
        file = cache / (key + '.entry')
        if fetch and not file.exists():
            packed = acquire(rows[key], src['source'])
            with file.open('xb') as stream:
                stream.write(packed)
        data = decode(file.read_bytes(), rows[key])
        return dict(**rows[key], entry_sha256=digest(file), mesh_sha256=sha256(data).hexdigest())

    with ThreadPoolExecutor(max_workers=4) as jobs:
        manifest = dict(zip(rows, jobs.map(check, rows)))
    require(len(set(v['mesh_sha256'] for v in manifest.values())) == len(rows), 'Duplicate reference')
    save(ROOT / 'inventory.json', dict(plan=PIN, members=manifest), fetch)
    return manifest


def seal(write=False):
    """Bind both actor pairs before computing or displaying any held-out morphology."""
    cfg = freeze()
    if write:
        require(not any((ROOT / f).exists() for f in ('results.json', 'renders')), 'Already unblinded')
    files = {v: {a: digest(actor_file(v, a)) for a in ACTORS} for v in VERSIONS}
    require(files['v11'] == cfg['v11'], 'Unexpected baseline')
    save(ROOT / 'actors.json', dict(lock=digest(ROOT / 'lock.json'), actors=files), write)


def meshes():
    seal()
    rows = collection()
    src = protocol()
    for key, row in rows.items():
        obj = decode((ROOT / 'data' / (key + '.entry')).read_bytes(), row)
        points, indices = obj.split(b'\nf ', 1)
        p = np.fromstring(points.replace(b'v ', b'').decode('ascii'), sep=' ').reshape(-1, 3)
        f = np.fromstring(indices.replace(b'\nf ', b' ').decode('ascii'), dtype='<i4', sep=' ').reshape(-1, 3)-1
        require(p.shape == (33390, 3) and np.isfinite(p).all() and
                sha256(f.tobytes()).hexdigest() == src['topology_i32_sha256'], 'Unexpected topology')
        yield key, (p-p[CENTRAL_TIP])*SCALE, f
    for v in VERSIONS:
        for a in ACTORS:
            yield v + '/' + a, *actor_mesh(actor_file(v, a), a)


def support(p, faces, rows, cutoff, directions):
    """Exact piecewise-linear horizontal contour. A clipped edge may supply an extremum."""
    tri = p[faces]
    ymin, ymax = tri[:, :, 1].min(1), tri[:, :, 1].max(1)
    out = []
    for y in rows:
        t = tri[(ymin <= y) & (y < ymax)]
        above = t[:, :, 1] > y
        i, j = np.nonzero(above != above[:, [1, 2, 0]])
        a, b = t[i, j], t[i, (j+1) % 3]
        pts = a + (b-a)*((y-a[:, 1])/(b[:, 1]-a[:, 1]))[:, None]
        segments = pts.reshape(-1, 2, 3)
        segments = segments[segments[:, :, 2].max(1) >= cutoff]
        require(len(segments), 'No triangle at requested section')
        i, j = np.nonzero(segments[:, :, 2] < cutoff)
        a, b = segments[i, j], segments[i, 1-j]
        segments[i, j] = a + (b-a)*((cutoff-a[:, 2])/(b[:, 2]-a[:, 2]))[:, None]
        xz = segments.reshape(-1, 3)[:, [0, 2]]
        out.append((xz @ directions.T).max(0))
    return np.asarray(out).T


def measure(p, f, cfg, pitch=0.):
    if pitch:
        theta = np.deg2rad(pitch)
        c, s = np.cos(theta), np.sin(theta)
        p = p @ np.array([[1., 0., 0.], [0., c, s], [0., -s, c]])
    rows = np.arange(*cfg['rows'])
    axes = np.array(list(cfg['supports'].values()), float)
    axes /= np.linalg.norm(axes, axis=1)[:, None]
    out = dict(zip(cfg['supports'], support(p, f, rows, cfg['depth_cutoff'], axes)))
    if not pitch:
        x, y, z = np.moveaxis(raster(p, f, 65), -1, 0)
        for name, (a, b, c, d) in cfg['regions_absx_y_inclusive'].items():
            out[name] = z[(abs(x) >= a) & (abs(x) <= b) & (y >= c) & (y <= d)]
    return out


def compare(ref, sample):
    """Rows = separate people. Columns = matching heights or rays. Never pool missing samples."""
    valid = np.isfinite(ref).all(0) & np.isfinite(sample).all(0)
    require(valid.any(), 'Missing common support')
    ref, sample = ref[:, valid], sample[:, valid]
    lo, median, hi = np.quantile(ref, [.1, .5, .9], axis=0)
    real_pairs = [np.abs(ref[i]-ref[j]).mean() for i, j in combinations(range(len(ref)), 2)]
    shared = dict(common=int(valid.sum()), requested=len(valid), real_pair_mae=float(np.mean(real_pairs)))
    result = []
    for candidate in sample:
        err = np.abs(ref - candidate).mean(1)
        outside = np.maximum(0., np.maximum(lo-candidate, candidate-hi))
        result.append(dict(per_subject=err.tolist(), mae=float(err.mean()),
                           median_mae=float(np.abs(candidate-median).mean()),
                           signed=float((candidate-median).mean()),
                           within=float((outside == 0.).mean()), excess=float(outside.mean())))
    return shared, result, [a.tolist() for a in (lo, median, hi)]


def evaluate(write=False):
    cfg = plan()
    tests = cfg['test']
    keys = [v + '/' + a for v in VERSIONS for a in ACTORS]
    observed = {}
    for k, p, f in meshes():
        observed[k] = measure(p, f, cfg)
        if k in keys:
            for pitch in cfg['pitch_sensitivity_deg']:
                observed[f'{k}/{pitch}'] = measure(p, f, cfg, pitch)
    report = dict(plan=PIN, actors=digest(ROOT / 'actors.json'), source=digest(ROOT / 'inventory.json'),
                  rows=np.arange(*cfg['rows']).tolist(), subjects=tests, measures={})
    for name in observed[keys[0]]:
        contour = name in cfg['supports']
        ids = keys + ([f'{k}/{p}' for k in keys for p in cfg['pitch_sensitivity_deg']] if contour else [])
        ref, raw = (np.stack([observed[k][name] for k in group]) for group in (tests, ids))
        summary, values, bands = compare(ref, raw)
        entry = dict(**summary, items=dict(zip(ids, values)))
        if contour:
            require(summary['common'] == len(report['rows']), 'Incomplete section series')
            entry.update(bands=bands, curves={k: observed[k][name].tolist() for k in keys})
        report['measures'][name] = entry
        print(name, summary['common'], '/', summary['requested'], round(summary['real_pair_mae'], 3),
              {k: round(entry['items'][k]['mae'], 3) for k in keys}, flush=True)
    save(ROOT / 'results.json', report, write)
    return report


if __name__ == '__main__':
    cli = ArgumentParser(description=__doc__)
    cli.add_argument('task', choices=['freeze', 'fetch', 'seal', 'evaluate'])
    cli.add_argument('--write', action='store_true', help='Create new evidence; default verifies existing files')
    args = cli.parse_args()
    if args.task == 'fetch':
        data = collection(args.write)
        print(len(data), 'independent AU0 members verified', sum(v['hi']-v['lo']+1 for v in data.values()))
    else:
        dict(freeze=freeze, seal=seal, evaluate=evaluate)[args.task](args.write)

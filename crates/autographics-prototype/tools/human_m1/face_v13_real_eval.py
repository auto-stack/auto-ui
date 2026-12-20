"""Locked third-party panel. Only anonymous standardized AU0, after candidate sealing."""
from argparse import ArgumentParser
from concurrent.futures import ThreadPoolExecutor
from hashlib import sha256
from pathlib import Path
from zipfile import ZipFile

import numpy as np

from bake import WORK
from face_v6_donors import CENTRAL_TIP, GROUPS, SCALE
from face_v10 import save
from face_v10_blind_data import acquire, decode, protocol
from face_v12_real import actor_mesh
import face_v12_real_eval as old
from mv_measure import digest, read_json
from verify import require

HERE = Path(__file__).parent
ROOT = WORK / 'face-v13-lab/real'
ENGINE = WORK / 'face-v12-lab/runtime/age-asset.exe'
SPEC = HERE / 'face_v13_real.at'
PIN = '6eb4fc70d8447928acf84b1b4dc45b1e671a493eb5e574accf7d1cd76261b6ea'
ACTORS = old.ACTORS
VERSIONS = ('v11', 'v12', 'v13')
KEYS = tuple(v + '/' + a for v in VERSIONS for a in ACTORS)
PAIRS = dict(front=('front_neg', 'front_pos'), yaw=('plus45', 'minus45'))


def plan():
    require(sha256(SPEC.read_bytes().replace(b'\r\n', b'\n')).hexdigest() == PIN, 'Plan changed')
    cfg, prev, src = read_json(SPEC), old.plan(), protocol()
    repeat = read_json(HERE / 'face_v10_blind_confirm.at')['test']
    prior = set(GROUPS['train'] + GROUPS['test']) | set(src['blind']) | set(repeat)
    pool = {f'ast{i:03d}' for i in range(5, 99)} - prior
    order = sorted(pool, key=lambda k: sha256(('AGE/AST/V12/1/' + k).encode('ascii')).digest())
    require(len(order) == 32 and order == cfg['development'] + cfg['test'] and
            prev['test'] == cfg['development'] and src['source'] == cfg['source'] and
            cfg['v12_protocol'] == old.PIN, 'Panel overlap or changed protocol')
    return {**prev, **cfg}


def freeze(write=False):
    cfg = plan()
    old.freeze()
    old.seal()
    require(digest(old.ROOT / 'actors.json') == cfg['v12_actors'] and
            digest(old.ROOT / 'results.json') == cfg['v12_results'] and
            digest(ENGINE) == cfg['renderer'], 'Changed V12 baseline')
    if write:
        require(not (ROOT / 'actors.json').exists() and not (ROOT / 'data').exists(),
                'Protocol must precede candidate lock and acquisition')
    files = ['face_v13_real_eval.py', 'face_v12_real_eval.py', 'face_v12_real.py', 'face_v8_calibration.py',
             'face_v6_donors.py', 'face_v10_motion.py', 'face_v10_blind_data.py', 'face_v10_blind_confirm.at',
             'face_v12_real.at', 'nose_v5_mesh.py', 'nose_views.py']
    lock = dict(plan=PIN, test=cfg['test'], development=cfg['development'],
                code={filename: digest(HERE / filename) for filename in files})
    save(ROOT / 'lock.json', lock, write)
    return cfg


def seal(write=False):
    """Require immutable GLBs for all six candidates before requesting any AU0 bytes."""
    cfg = freeze()
    if write:
        require(not any((ROOT / f).exists() for f in ('data', 'inventory.json', 'results.json', 'renders')),
                'Already acquired or unblinded')
    files = {v: {a: digest(old.actor_file(v, a)) for a in ACTORS} for v in VERSIONS}
    prev = read_json(old.ROOT / 'actors.json')['actors']
    require(all(files[v] == prev[v] for v in old.VERSIONS) and files['v11'] == cfg['v11'], 'Baseline mismatch')
    save(ROOT / 'actors.json', dict(lock=digest(ROOT / 'lock.json'), actors=files), write)
    return cfg


def entries(cfg):
    """Read names, sizes, offsets and checksums from the existing central directory only."""
    src = protocol()
    tail = WORK / 'nose-unseen/public.last'
    require(digest(tail) == src['directory_sha256'], 'Changed OSF archive directory')
    with ZipFile(tail) as archive:
        rows = sorted(archive.infolist(), key=lambda v: v.header_offset)
    ends = {a.filename: (a, b.header_offset) for a, b in zip(rows, rows[1:])}
    start = src['archive_bytes'] - tail.stat().st_size
    members = {}
    for k in cfg['test']:
        name = f'ASTFace_Public/{k}/Standardized Meshes/{k}_au0.obj'
        info, end = ends[name]
        require(500000 < end-info.header_offset < 800000 and info.compress_type == 8 and
                info.file_size < 2500000 and 0 <= info.header_offset+start < end+start <= src['archive_bytes'],
                'Invalid member')
        members[k] = dict(name=name, lo=start+info.header_offset, hi=start+end-1, compressed=info.compress_size,
                          size=info.file_size, crc=info.CRC)
    return members


def collection(fetch=False):
    cfg = seal()
    rows = entries(cfg)
    cache = ROOT / 'data'
    if fetch:
        cache.mkdir(exist_ok=True)

    def check(key):
        path = cache / (key + '.entry')
        if fetch and not path.exists():
            blob = acquire(rows[key], cfg['source'])
            with path.open('xb') as output:
                output.write(blob)
        obj = decode(path.read_bytes(), rows[key])
        return dict(**rows[key], entry_sha256=digest(path), mesh_sha256=sha256(obj).hexdigest())

    with ThreadPoolExecutor(max_workers=4) as jobs:
        manifest = dict(zip(rows, jobs.map(check, rows)))
    other = read_json(old.ROOT / 'inventory.json')['members']
    require(len({m['mesh_sha256'] for m in [*manifest.values(), *other.values()]}) == 32,
            'Duplicate development or validation surface')
    save(ROOT / 'inventory.json', dict(plan=PIN, actors=digest(ROOT / 'actors.json'), members=manifest), fetch)
    return manifest


def meshes():
    """Yield disjoint test/development identities, then all three AGE pairs once."""
    src = protocol()
    for key, row in collection().items():
        obj = decode((ROOT / 'data' / (key+'.entry')).read_bytes(), row)
        points, indices = obj.split(b'\nf ', 1)
        p = np.fromstring(points.replace(b'v ', b'').decode('ascii'), sep=' ').reshape(-1, 3)
        f = np.fromstring(indices.replace(b'\nf ', b' ').decode('ascii'), dtype='<i4', sep=' ').reshape(-1, 3)-1
        require(p.shape == (33390, 3) and f.shape == (66190, 3) and np.isfinite(p).all() and
                sha256(f.tobytes()).hexdigest() == src['topology_i32_sha256'], 'Unexpected topology')
        yield key, (p - p[CENTRAL_TIP])*SCALE, f
    yield from old.meshes()
    for key in ACTORS:
        yield 'v13/'+key, *actor_mesh(old.actor_file('v13', key), key)


def panel(cfg, group, observed):
    people = cfg[group]
    src = ROOT if group == 'test' else old.ROOT
    report = dict(plan=PIN, actors=digest(ROOT / 'actors.json'), source=digest(src / 'inventory.json'),
                  rows=np.arange(*cfg['rows']).tolist(), subjects=people, measures={}, panel=group)
    for name in observed[KEYS[0]]:
        contour = name in cfg['supports']
        ids = list(KEYS)
        if contour:
            ids.extend(f'{k}/{p}' for k in KEYS for p in cfg['pitch_sensitivity_deg'])
        ref, raw = (np.stack([observed[k][name] for k in batch]) for batch in (people, ids))
        summary, values, bands = old.compare(ref, raw)
        entry = dict(**summary, items=dict(zip(ids, values)))
        if contour:
            require(summary['common'] == len(report['rows']), 'Incomplete contour')
            entry.update(bands=bands, curves={k: observed[k][name].tolist() for k in KEYS})
        report['measures'][name] = entry
    return report


def paired(cfg, report):
    """All differences are paired within the subject before any resampling."""
    n = len(report['subjects'])
    draws = np.random.default_rng(cfg['seed']).integers(n, size=(cfg['draws'], n))
    out = dict(subjects=report['subjects'], metrics={})
    metrics = report['measures']
    for label, names in {**PAIRS, **{key: (key,) for key in metrics}}.items():
        parts = [metrics[name] for name in names]
        baseline = float(np.mean([p['real_pair_mae'] for p in parts]))
        data = out['metrics'][label] = dict(real_pair_mae=baseline, actors={})
        poses = [0] + (cfg['pitch_sensitivity_deg'] if names[0] in cfg['supports'] else [])
        for key in ACTORS:
            rows = data['actors'][key] = {}
            for pitch in poses:
                suffix = '/'+str(pitch) if pitch else ''
                def by_subject(version):
                    return np.mean([part['items'][version+'/'+key+suffix]['per_subject'] for part in parts], axis=0)
                x = np.stack([by_subject(v) for v in VERSIONS])
                require(x.shape == (3, n) and np.isfinite(x).all(), 'Incomplete paired scores')
                d = x[2] - x[1]
                rows[str(pitch)] = dict(
                    mae=dict(zip(VERSIONS, x.mean(1).tolist())), v13_minus_v12=float(d.mean()),
                    v13_minus_v11=float((x[2]-x[0]).mean()), per_subject=d.tolist(),
                    improved=int((d < -1e-9).sum()), worsened=int((d > 1e-9).sum()),
                    interval=np.quantile(d[draws].mean(1), [.025, .975]).tolist())
    return out


def evaluate(write=False):
    cfg = seal()
    observed = {}
    for key, p, f in meshes():
        observed[key] = old.measure(p, f, cfg)
        if key in KEYS:
            for pitch in cfg['pitch_sensitivity_deg']:
                observed[f'{key}/{pitch}'] = old.measure(p, f, cfg, pitch)
    reports = {g: panel(cfg, g, observed) for g in ('test', 'development')}
    before = read_json(old.ROOT / 'results.json')
    for label, prev in before['measures'].items():
        now = reports['development']['measures'][label]
        if now['common'] == prev['requested']:
            require(all(now['items'][key] == values for key, values in prev['items'].items()),
                    'Old panel failed to replicate')
    scores = {g: paired(cfg, rpt) for g, rpt in reports.items()}
    for g, rpt in reports.items():
        save(ROOT / ('results.json' if g == 'test' else g+'.json'), rpt, write)
        for a in ACTORS:
            print(g, a, 'yaw', scores[g]['metrics']['yaw']['actors'][a]['0'], flush=True)
    save(ROOT / 'paired.json', scores, write)


if __name__ == '__main__':
    cli = ArgumentParser(description=__doc__)
    cli.add_argument('task', choices=['freeze', 'seal', 'fetch', 'evaluate'])
    cli.add_argument('--write', action='store_true')
    args = cli.parse_args()
    if args.task == 'fetch':
        members = collection(args.write)
        print(len(members), 'AU0 verified', sum(v['hi']-v['lo']+1 for v in members.values()))
    else:
        dict(freeze=freeze, seal=seal, evaluate=evaluate)[args.task](args.write)

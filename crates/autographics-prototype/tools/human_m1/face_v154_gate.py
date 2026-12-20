"""Per-actor, per-cohort, per-region real scan regression limits, never a blind test."""
from argparse import ArgumentParser
from pathlib import Path

import numpy as np

from bake import WORK
from face_v10 import save
from face_v12_real import actor_mesh
from face_v12_real_eval import measure, compare
from face_v153_panels import PANELS, ACTORS, PAIRS, ast, hut
from face_v154_tissue import PLAN
from mv_measure import digest, read_json
from verify import require

REFERENCE = 'b7c91c5a42c84ff8f8f9517082cd69fdd5e4f0bc3ec8ff27ab9d06dc1bfdfc58'
MEAN_LIMIT, PERSON_LIMIT, EPS = .01, .05, 1.e-8
LAB = WORK/'face-v15-4-lab'


def limits(old, new):
    old, new = np.asarray(old), np.asarray(new)
    require(old.shape == new.shape == (16,) and np.isfinite([old,new]).all(),
            'Missing scan observations')
    delta = new-old
    return dict(before=float(old.mean()), after=float(new.mean()), delta=float(delta.mean()),
                improved=int((delta < -EPS).sum()), worse=int((delta > EPS).sum()),
                delta_by_subject=delta.tolist(), max_delta=float(delta.max()),
                passed=bool(delta.mean() <= MEAN_LIMIT+EPS and delta.max() <= PERSON_LIMIT+EPS))


def panel(raw, obs):
    people = raw['subjects']
    require(len(people) == len(set(people)) == 16, 'Changed historical sample')
    stages = [v+'/'+k for v in ('old','bare') for k in ACTORS]
    scores, coverage = {}, {}
    for label, pinned in raw['coverage'].items():
        ref = np.stack([obs[k][label] for k in people])
        candidates = np.stack([obs[s][label] for s in stages])
        valid, items, _ = compare(ref, candidates)
        require(valid['common'] == valid['requested'] == pinned['common'] and
                abs(valid['real_pair_mae']-pinned['real_pair_mae']) < EPS, 'Scan coverage drift')
        coverage[label] = valid
        scores[label] = {s: row['per_subject'] for s, row in zip(stages,items)}
    result = {}
    for label, axes in {**PAIRS, **{axis: (axis,) for axis in scores}}.items():
        result[label] = {}
        for k in ACTORS:
            old, new = [np.mean([scores[a][s+'/'+k] for a in axes], axis=0) for s in ('old', 'bare')]
            require(abs(old.mean()-raw['errors'][label][k]['after']) < EPS, 'V15.3 replay drift')
            result[label][k] = limits(old,new)
    return dict(subjects=people, errors=result, coverage=coverage)


def evaluate(models):
    require(set(models) == set(ACTORS), 'Need both final V15.4 neutral heads')
    root = WORK/'face-v15-3-lab'
    require(digest(root/'panels.json') == REFERENCE, 'Changed V15.3 scan record')
    previous = read_json(root/'panels.json')
    cfg = hut.plan()
    obs, hashes = {}, {}
    for k in ACTORS:
        old = root/'final'/k/'bare'/(k+'.glb')
        require(digest(old) == PLAN[k]['source'], 'Changed V15.3 model')
        p, f = actor_mesh(old,k)
        q, g = actor_mesh(Path(models[k]),k)
        require(np.array_equal(f,g) and p.shape == q.shape, 'Changed scan topology')
        obs['old/'+k], obs['bare/'+k] = measure(p,f,cfg), measure(q,g,cfg)
        hashes[k] = dict(v153=digest(old), v154=digest(Path(models[k])))
    for key,p,f in ast.meshes():
        if '/' not in key:
            obs[key] = measure(p,f,cfg)
    for key,row in hut.collection().items():
        p,f,_ = hut.decode((hut.ROOT/'data'/row['file']).read_bytes())
        obs[key] = measure(p,f,cfg)
    groups, fails, regressions = {}, [], []
    for name,(path, expected) in PANELS.items():
        require(digest(path) == expected == previous['sources'][name], 'Changed scan set')
        group = groups[name] = panel(previous['groups'][name], obs)
        for label, by_actor in group['errors'].items():
            for k, row in by_actor.items():
                item = '/'.join([name,label,k])
                if row['delta'] > EPS:
                    regressions.append(item)
                if not row['passed']:
                    fails.append(item)
    require(len({p for g in groups.values() for p in g['subjects']}) == 48, 'Repeated identity')
    return dict(protocol='Previously seen AU0 scans, AST nominal mm / HUTUBS mm, no pooling. '
                'All paired mean deltas and all individual increases must stay within limits.',
                v153=REFERENCE, mean_limit=MEAN_LIMIT, individual_limit=PERSON_LIMIT,
                failures=fails, regressions=regressions, passed=not fails, models=hashes, groups=groups)


def run(models, write=False):
    report = evaluate(models)
    save(LAB/'gate.json', report, write)
    return report


if __name__ == '__main__':
    cli = ArgumentParser(description=__doc__)
    for k in ACTORS:
        cli.add_argument('--'+k, required=True, type=Path)
    cli.add_argument('--write', action='store_true')
    args = cli.parse_args()
    result = run({k:getattr(args,k) for k in ACTORS}, args.write)
    print('Mean regressions',result['regressions'], 'Failures',result['failures'])
    raise SystemExit(0 if result['passed'] else 1)

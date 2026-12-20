"""Re-measure the three *previously seen* scan panels, no download or new blind claim."""
from argparse import ArgumentParser

import numpy as np

from bake import WORK
from face_v10 import save
from face_v12_real import actor_mesh
from face_v12_real_eval import measure, compare
import face_v13_real_eval as ast
import face_v14_real_eval as hut
from face_v153_shape import ACTORS, inputs
from mv_measure import read_json, digest
from verify import require

PANELS = {
    'ast12': (ast.ROOT/'development.json', '127d167b7a969a36a75a6297dadde4206e3cc6f58d72363570f2e7933bf09a04'),
    'ast13': (ast.ROOT/'results.json', 'f4ceab1c4ba6d69ebb9f1b489fd151983719ae03218137351649d30682ec36e8'),
    'hutubs': (hut.ROOT/'results.json', '0590c3447be386b5a5127d0a7dc2ed498e7fb03cbb2c7ef22ddd926d07db70af'),
}
PAIRS = dict(front=('front_neg', 'front_pos'), yaw=('plus45', 'minus45'))


def group(raw, observations, reference):
    result = {}
    people = raw['subjects']
    require(len(set(people)) == 16, 'Missing historical subjects')
    scores, coverage = {}, {}
    stages = ['old/'+k for k in ACTORS]+['bare/'+k for k in ACTORS]
    for label, pinned in raw['measures'].items():
        ref = np.stack([observations[member][label] for member in people])
        candidates = np.stack([observations[key][label] for key in stages])
        valid, items, _ = compare(ref, candidates)
        require(valid['common'] == pinned['common'] == valid['requested'], 'Shared scan coverage changed')
        coverage[label] = valid
        scores[label] = {name: np.array(row['per_subject']) for name, row in zip(stages, items)}
        for k in ACTORS:
            # V15.2 geometry is unchanged from V14 for the scan comparison.
            expected = reference['metrics'][label]['actors'][k]['0']['mae']['v14']
            require(abs(scores[label]['old/'+k].mean()-expected) < 1.e-7, 'V14 replay mismatch '+label)
    for label, axes in {**PAIRS, **{name: (name,) for name in scores}}.items():
        result[label] = {}
        for k in ACTORS:
            old, new = [np.mean([scores[a][s+'/'+k] for a in axes], axis=0) for s in ('old', 'bare')]
            diffs = new-old
            result[label][k] = dict(before=float(old.mean()), after=float(new.mean()),
                                    improved=int((diffs < -1.e-8).sum()), worse=int((diffs > 1.e-8).sum()),
                                    delta_by_subject=diffs.tolist())
    return dict(subjects=people, errors=result, coverage=coverage)


def evaluate(models):
    cfg = hut.plan()
    obs = {key: measure(*actor_mesh(path, key.split('/')[1]), cfg) for key, path in models.items()}
    for key, p, f in ast.meshes():
        if '/' not in key:
            obs[key] = measure(p, f, cfg)
    for key, row in hut.collection().items():
        p, f, _ = hut.decode((hut.ROOT/'data'/row['file']).read_bytes())
        obs[key] = measure(p, f, cfg)
    result = {}
    for name, (path, expected) in PANELS.items():
        require(digest(path) == expected, 'Changed population '+name)
        reference = (read_json(hut.ROOT/'paired.json') if name == 'hutubs'
                     else read_json(hut.ROOT.parent/'regression.json')[name])
        result[name] = group(read_json(path), obs, reference)
        for key in ('front', 'yaw', 'profile', 'cheek', 'chin', 'orbit'):
            print(name, key, [(round(x['before'], 3), round(x['after'], 3))
                              for x in result[name]['errors'][key].values()], flush=True)
    return dict(protocol='Old identities. Nose-relative supports and common rays, no new registration. '
                         'AST nominal mm and HUTUBS mm are separate.',
                sources={name: item[1] for name, item in PANELS.items()},
                models={s: digest(path) for s, path in models.items()}, groups=result)


def run(write):
    lab = WORK/'face-v15-3-lab'
    models = {}
    for k in ACTORS:
        models['old/'+k] = inputs(WORK, k)[0]
        models['bare/'+k] = lab/'actors'/k/'bare'/(k+'.glb')
    save(lab/'panels.json', evaluate(models), write)


if __name__ == '__main__':
    cli = ArgumentParser(description=__doc__)
    cli.add_argument('--write', action='store_true')
    run(cli.parse_args().write)

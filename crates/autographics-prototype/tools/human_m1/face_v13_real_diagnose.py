"""Post-hoc development panel only. Factor the sealed neutral shape in memory.

Never load the new identities here. No new actor, GLB or choice of parameters
is produced. The counterfactuals are algebraic diagnostics, not shipped poses.
"""
from argparse import ArgumentParser
import numpy as np

from bake import WORK
from face_v6_model import surface_component
from face_v10 import save
from face_v12_projection import mesh, ROWS
from face_v13_shape import solve, register, CONFIG
from face_v13_real_eval import old, seal, ROOT, ACTORS, PAIRS
from mv_measure import read_json, digest
from verify import require


def states(key):
    folder = ROOT.parent / 'actors' / key
    build = read_json(folder / 'build.json')
    recipe = build['shape']['params']
    require(build['shape']['config'] == digest(CONFIG) and recipe == read_json(CONFIG)[key], 'Shape drift')
    def load(mode):
        file = folder / mode / (key + '.glb')
        require(digest(file) == build['assets'][mode]['sha256'], 'Asset drift')
        return mesh(file.read_bytes(), key)
    p, f = load('old')
    q, g = load('shape')
    delivered, h = load('bare')
    require(digest(old.actor_file('v12', key)) == build['assets']['old']['sha256'] and
            np.array_equal(f, g) and np.array_equal(g, h), 'Topology or control drift')
    tip = ROWS['tip']
    skin = surface_component(p, f, 520)[0]
    move, _ = solve(WORK, key, p, f, skin, params=recipe)
    def block(params):
        offset = np.zeros_like(p)
        offset[:, 2] = register(p-p[tip], params)
        return offset
    z = block(recipe)
    equal = block(dict(recipe, upper_z=recipe['lower_z']))
    err = float(np.linalg.norm(q-(p+move+z), axis=1).max())
    require(err < .0002, 'Recomputed controls diverge from frozen shape')
    translated = delivered-z+[0., 0., recipe['lower_z']]
    require(np.allclose(translated-translated[tip], (delivered-z)-(delivered-z)[tip], atol=1.e-9, rtol=0),
            'Common rigid translation changed relative positions')
    variants = dict(v12=p, radial=p+move, register=p+z, shape=q, v13=delivered,
                    shape_equal=q+(equal-z), v13_equal=delivered+(equal-z), v13_rigid=translated)
    info = dict(build=digest(folder / 'build.json'), reconstruction_mm=err, parameters=recipe,
                anchors_z_mm={name:{anchor:float((v-p)[idx,2]) for anchor,idx in ROWS.items()}
                              for name,v in variants.items()})
    return info, {name:old.measure(v-v[tip], f, old.plan()) for name,v in variants.items()}


def diagnose(write=False):
    cfg = seal()
    pinned = read_json(ROOT / 'development.json')
    require(pinned['subjects'] == cfg['development'] and pinned['actors'] == digest(ROOT / 'actors.json'),
            'Expected the sealed V12 development split')
    # old.meshes reads the 16 V12 controls and V11 / V12 assets only.
    dev = {k:old.measure(p, f, cfg) for k,p,f in old.meshes() if k in cfg['development']}
    require(list(dev) == cfg['development'], 'Unexpected identity')
    out = dict(panel='development only, after unblinding', source=digest(ROOT / 'development.json'),
               actor_lock=digest(ROOT / 'actors.json'), code=digest(__file__), actors={})
    for key in ACTORS:
        info, states_measured = states(key)
        scores = {state:{} for state in states_measured}
        for label, original in pinned['measures'].items():
            refs = np.stack([d[label] for d in dev.values()])
            controls = np.stack([d[label] for d in states_measured.values()])
            stats, items, _ = old.compare(refs, controls)
            require(stats['common'] == original['common'] == stats['requested'], 'Unequal support')
            for name, values in zip(states_measured, items):
                if name in ('v12', 'v13'):
                    prev = original['items'][name+'/'+key]['per_subject']
                    require(np.allclose(values['per_subject'], prev, atol=1.e-7, rtol=0), 'Endpoint mismatch')
                scores[name][label] = values['mae']
        for name, values in scores.items():
            for label, fields in PAIRS.items():
                values[label] = float(np.mean([values[i] for i in fields]))
            print(key, name, *[round(values[n],4) for n in ('front','yaw','profile','orbit','cheek','chin')], flush=True)
        out['actors'][key] = dict(**info, scores=scores)
    save(ROOT / 'diagnose.json', out, write)


if __name__ == '__main__':
    cli = ArgumentParser(description=__doc__)
    cli.add_argument('--write', action='store_true')
    diagnose(cli.parse_args().write)

"""Reconstruct V9 identities directly from a compressed V8 base and Atom recipe.

--install BASE.af9 IDENTITY.at NEW.glb does not read training data. For a medium
resolution build choose the matching medium base and derived medium identity.
To generate and audit the latter, run after face_v9_size_check.py on both
templates and both registered identities. Never replace the full recipe.
"""
import argparse
from hashlib import sha256
from pathlib import Path

import numpy as np

from bake import WORK, write_json
from face_v6_views import pair
from face_v8_base import Head
from face_v9_model import ACTORS, CONFIG, bake
from face_v9_size import unpack, require
from face_v9_size_check import capture, difference, save
from face_v9_size_lod import lod, contacts
from mv_measure import read_json, digest
from nose_v5_mesh import parse, channel


def replay(base, recipe):
    blob, _, _ = bake(unpack(base.read_bytes()), read_json(recipe))
    return blob


def compare_positions(x, y):
    """Normals depend on the triangles. Position channels should still agree."""
    dx, bx = parse(x)
    dy, by = parse(y)
    p = dx['meshes'][0]['primitives'][0]
    require(p == dy['meshes'][0]['primitives'][0], 'Unexpected LOD layout')
    sections = [p['attributes'], *p['targets']]
    for idx in [p['indices'], *[idx for sec in sections for key, idx in sec.items() if key != 'NORMAL']]:
        require(np.array_equal(channel(dx, bx, idx), channel(dy, by, idx)), 'Drift in LOD attribute')
    return True


def evaluate(work, out, exe, pose, key):
    where = out/key
    where.mkdir(parents=True)
    review = work/'face-v8-review'
    shared = out.parent/'base'/key
    published = out.parent/'fit'/key
    identity = work/'face-v9-lab'/'fit'/pose/'identity.at'
    full = replay(shared/'full.af9', identity)
    require(full == (published/'full'/(key+'.glb')).read_bytes() ==
            (identity.parent/(key+'.glb')).read_bytes(), 'Full identity replay mismatch')
    # Check the template and the deterministic row remap before deriving a new
    # recipe. The original identity and full base continue to be immutable.
    high = unpack((shared/'full.af9').read_bytes())
    low, _ = lod(high, key, review, check=False)
    require(low == unpack((shared/'lod.af9').read_bytes()), 'Different reduced template')
    rec = read_json(identity)
    derived = dict(rec, base_sha256=sha256(low).hexdigest(),
                   lod=dict(parent_base_sha256=rec['base_sha256'], parent_recipe_sha256=digest(identity),
                            parent_glb_sha256=sha256(full).hexdigest()))
    recipe = where/'medium.at'
    write_json(recipe, derived)
    rebuilt = replay(shared/'lod.af9', recipe)
    exact = compare_positions(rebuilt, (published/'lod'/(key+'.glb')).read_bytes())
    info = contacts(rebuilt, Head(pair(review, key)[1]/(key+'.glb'), key))
    require(all(not r['skin_flips'] and not r['skin_crossings'] and not r['degenerate']
                for r in info.values()) and not info['oral']['total_crossings'], 'LOD contact error')
    capture(exe, pair(review, key, True)[1], key, key, where/'medium', rebuilt)
    result = dict(pose=pose, template_full_bytes=(shared/'full.af9').stat().st_size,
                  template_medium_bytes=(shared/'lod.af9').stat().st_size,
                  recipe_full_bytes=identity.stat().st_size, recipe_medium_bytes=recipe.stat().st_size,
                  full_glb_sha256=sha256(full).hexdigest(), medium_glb_sha256=sha256(rebuilt).hexdigest(),
                  medium_channels_except_normals_exact=exact, contacts=info,
                  full_to_medium=difference(published/'full/shots', where/'medium/shots'),
                  medium_normal_change=difference(published/'lod/shots', where/'medium/shots'))
    write_json(where/'identity.json', result)
    print(key, result['recipe_medium_bytes'],
          {n:round(v['mae_rgb_255'], 5) for n, v in result['full_to_medium'].items()}, flush=True)
    return result


def audit(work, exe):
    folder = work/'face-v9-lab'/'size'/'identity'
    tests = {key:evaluate(work, folder, exe, pose, key) for pose, key in ACTORS.items()}
    total = {level:CONFIG.stat().st_size+sum(
        r['template_'+level+'_bytes']+r['recipe_'+level+'_bytes'] for r in tests.values())
        for level in ('full','medium')}
    write_json(folder/'report.json', dict(cases=tests, config_bytes=CONFIG.stat().st_size,
                                          config_sha256=digest(CONFIG), totals=total))
    print(total)


if __name__ == '__main__':
    parser = argparse.ArgumentParser(description=__doc__)
    parser.add_argument('--work', type=Path, default=WORK)
    parser.add_argument('--exe', type=Path)
    parser.add_argument('--install', nargs=3, type=Path, metavar=('BASE_AF9','IDENTITY_AT','NEW_GLB'))
    args = parser.parse_args()
    if args.install:
        base, recipe, dest = args.install
        save(dest, replay(base, recipe))
    else:
        root = args.work.resolve()
        audit(root, (args.exe or root/'nose-v4-work/age-asset.exe').resolve())

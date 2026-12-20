"""Local, training-only neutral surface prior. No holdout I/O or image model."""
from functools import lru_cache

import numpy as np

from bake import WORK
from face_v6_donors import GROUPS, load_group
from face_v8_calibration import raster
from face_v10_motion import marks
from nose_v5_mesh import channel, parse
from nose_views import CENTRES
from verify import require


def actor_mesh(file, key):
    """Read the shipped base POSITION in the AU0 nose-relative axes, without refitting."""
    doc, buf = parse(file.read_bytes())
    prim = doc['meshes'][0]['primitives'][0]
    p = channel(doc, buf, prim['attributes']['POSITION']).astype(float) * 1000.
    f = channel(doc, buf, prim['indices']).reshape(-1, 3)
    p -= np.array(CENTRES[key]) * 1000.
    tip = p[marks()['tip']].copy()
    require(doc['nodes'][0]['name'] == key and np.linalg.norm(tip) < 25 and
            np.isfinite(p).all() and f.max() < len(p), 'Invalid AGE surface')
    return p - tip, f


@lru_cache(maxsize=1)
def prior():
    """V6 train AU0 in nominal mm. z arrays indexed by [y+80, x+80], NaN outside coverage.

    Set p -= p[face_v10_motion.marks()['tip']].copy() on the AGE mesh first.
    Positive z points forward, positive y up. No absolute metric scale calibration.
    """
    cases = load_group(WORK / 'face-v6-donors', 'train')
    require(tuple(cases) == GROUPS['train'] and len(cases) == 40, 'Unexpected training split')
    z = np.stack([raster(p, f, 80)[:, :, 2] for p, f, _ in cases.values()])
    n = np.isfinite(z).sum(0)
    ok = n >= 36
    bands = np.full((3, *n.shape), np.nan)
    bands[:, ok] = np.nanquantile(z[:, ok], [.1, .5, .9], axis=0)
    axis = np.arange(-80, 81)
    for a in (axis, n, bands):
        a.setflags(write=False)
    return dict(x=axis, y=axis, n=n, p10=bands[0], z=bands[1], p90=bands[2])

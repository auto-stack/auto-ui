"""Neutral V14 identity reconstruction in fixed registration. No image input to replay."""
from hashlib import sha256
from pathlib import Path

import numpy as np
from scipy import sparse as sp
from scipy.sparse.linalg import spsolve
from scipy.spatial import cKDTree

from face_v6_finish import area_vector
from face_v6_model import rotate
from face_v8_calibration import assets, raster
from face_v9_field import (CONFIG, controls, design, fit, partition, sample, scan_mask,
                           usable, warp, window)
from face_v9_inputs import POINTS, mapped
from face_v11_eye import socket
from face_v12_eye import CHART
from face_v12_projection import mesh
from mv_measure import digest, read_json
from nose_v5_mesh import parse, channel, repack
from nose_views import CENTRES
from surface import normals, smooth
from verify import require

SPEC = Path(__file__).with_suffix('.at')
PLAN = read_json(SPEC)
BASE = read_json(CONFIG)
DETAIL = PLAN['detail']
UNIT = BASE['control_unit_mm']
CREDIT = ('Derived locally from HSRD-100 by Digital Reality Lab, CC BY 4.0, '
          'https://huggingface.co/datasets/digitalrealitylab/HSRD-100 '
          'https://creativecommons.org/licenses/by/4.0/ . AGE neutral shape study.')


def geometry(blob, rec):
    case = PLAN['cases'][rec['pose']]
    k = rec['actor']
    require(k == case['actor'] and sha256(blob).hexdigest() == case['v14']
            and digest(CONFIG) == PLAN['field_sha256'], 'Unregistered source')
    for key, limit in [('rotation_rad', .8), ('translation_mm', 12.)]:
        v = np.asarray(rec[key])
        require(v.shape == (3,) and v.dtype.kind in 'fi' and np.linalg.norm(v) < limit, 'Invalid pose')
    p, f = mesh(blob, k)
    q = mapped(rec, p)
    doc, b = parse(blob)
    attr = doc['meshes'][0]['primitives'][0]['attributes']
    uv = channel(doc, b, attr['TEXCOORD_0'])
    globe = (abs(uv - CHART) < .031).all(1)
    require(globe.sum() == 7168, 'Globe layout changed')
    groups = [globe & (p[:, 0] * sign > 0) for sign in (-1, 1)]
    eyes = np.array([socket(q[group])[0] for group in groups])
    return q, f, groups, eyes


def anchors(work, rec, q):
    """Carry the V8 source points by their nearest shared vertex displacement."""
    old, _, sha = assets(work/'face-v8-review', rec['actor'])
    require(sha == PLAN['cases'][rec['pose']]['v8'], 'Source topology changed')
    before = mapped(rec, old)
    src = np.array([rec['points'][k]['source'] for k in POINTS])
    gap, ids = cKDTree(before).query(src)
    require(gap.max() < 1. and np.linalg.norm(q[ids]-before[ids], axis=1).max() < 10.,
            'Lost registered landmark')
    return {k: dict(rec['points'][k], source=xyz.tolist())
            for k, xyz in zip(POINTS, src + q[ids] - before[ids])}


def weights(p, eyes):
    # Same rigid zone as the primary solve. Each orbit has a dedicated DOF.
    w = BASE['eyes']
    r = np.linalg.norm(p[:, None, :] - eyes[None, :, :], axis=2)
    lock = smooth(w['blend_mm'], w['rigid_mm'], r)
    require((lock.sum(1) <= 1.).all(), 'Overlapping orbit locks')
    return window(p) * (1. - lock.sum(1)), lock


def refine(p, eyes, residual):
    """Jointly fit free surface controls and two rigid socket offsets with robust IRLS."""
    free, lock = weights(p, eyes)
    a = sp.hstack([design(p[:, :2], DETAIL).multiply(free[:, None]), sp.csr_matrix(lock)],
                  format='csr')
    n = 2 * DETAIL['half'] + 1
    d = sp.diags([1., -2., 1.], [0, 1, 2], shape=(n-2, n))
    bend = d.T @ d
    reg = DETAIL['ridge'] * sp.eye(n*n) + DETAIL['bend'] * sp.kronsum(bend, bend)
    reg = sp.block_diag([reg, sp.eye(2)])
    wt = np.ones(len(p))
    for _ in range(DETAIL['steps']):
        at = a.multiply(wt[:, None]).T
        coef = spsolve((at @ a + reg).tocsc(), at @ residual)
        wt = np.minimum(1., DETAIL['huber_mm']/np.maximum(1.e-8, abs(a @ coef - residual)))
    require(np.isfinite(coef).all(), 'Nonfinite coefficients')
    limits = bounds()
    return np.rint(np.clip(coef/UNIT, -limits, limits)).astype(int)


def bounds():
    return np.r_[np.full((2*DETAIL['half']+1)**2, DETAIL['limit_mm']),
                 [DETAIL['socket_mm']]*2] / UNIT


def detail(p, eyes, ticks):
    raw = np.asarray(ticks, dtype=object)
    limits = bounds()
    require(raw.shape == limits.shape and all(type(x) is int for x in raw)
            and np.all(abs(raw) <= limits), 'Expected bounded integer detail ticks')
    values = raw.astype(float)*UNIT
    n = 2 * DETAIL['half'] + 1
    free, lock = weights(p, eyes)
    dz = sample(p, values[:-2].reshape(n, n, 1), DETAIL['pitch_mm'])[:, 0]
    out = p.copy()
    out[:, 2] += free*dz + lock @ values[-2:]
    return out


def rasterize(p, faces):
    return raster(p, usable(p, faces), 100)


def report(q, p, f, groups):
    a, b = area_vector(q, f), area_vector(p, f)
    ratio = np.linalg.norm(b, axis=1)/np.linalg.norm(a, axis=1)
    drift = 0.
    for group in groups:
        delta = (p-q)[group]
        drift = max(drift, float(np.linalg.norm(delta-delta.mean(0), axis=1).max()))
    return dict(area_ratio=[float(ratio.min()), float(ratio.max())],
                reversals=int(np.count_nonzero((a*b).sum(1) <= 0)),
                max_shift_mm=float(np.linalg.norm(p-q, axis=1).max()), globe_drift_mm=drift)


def safe(stats):
    lo, hi = DETAIL['area_bounds']
    a, b = stats['area_ratio']
    return (lo < a and b < hi and stats['reversals'] == 0 and stats['globe_drift_mm'] < .0003
            and stats['max_shift_mm'] < DETAIL['max_shift_mm'])


def split(scan, fold):
    cfg = dict(BASE['scan_split'], fold=fold)
    require(type(fold) is int and 0 <= fold < cfg['modulus'], 'Unknown fold')
    return partition(scan[..., 0], scan[..., 1], cfg)


def solve(inputs, points, rec, scan, fold):
    q, f, groups, eyes = inputs
    hidden = split(scan, fold)
    train = scan.copy()
    train[hidden, 2] = np.nan  # mask before validity, residuals, clipping or IRLS
    cfg = dict(BASE, scan_split=dict(BASE['scan_split'], fold=fold))
    field = fit(q, f, eyes, points, train, cfg)
    xy, z = controls(field, cfg)
    coarse = warp(q, eyes, xy, z, cfg)
    centers = warp(eyes, eyes, xy, z, cfg)
    grid = rasterize(coarse, f)
    residual = train[..., 2] - grid[..., 2]
    valid = scan_mask(train) & np.isfinite(residual) & (abs(residual) < 12.)
    require(valid.sum() > 9500 and not (valid & hidden).any(), 'Bad detail coverage')
    ticks = refine(grid[valid], centers, residual[valid])
    # Backtracking uses mesh safety only, never an evaluation score.
    for step in (1., .75, .5, .25, 0.):
        values = np.rint(ticks*step).astype(int).tolist()
        moved = detail(coarse, centers, values)
        if safe(report(q, moved, f, groups)):
            break
    else:
        raise ValueError('No safe neutral fit')
    recipe = dict(version=PLAN['version'], config=digest(SPEC), fold=fold, field=field,
                  detail=values, detail_cells=int(valid.sum()), step=step, credit=CREDIT,
                  **{k: rec[k] for k in ('actor', 'pose', 'rotation_rad', 'translation_mm')})
    return recipe, coarse, moved


def positions(p, rec):
    xyz = mapped(rec, p, inverse=True)
    return np.asarray(xyz*.001 + CENTRES[rec['actor']], dtype='<f4')


def rebuild(blob, recipe):
    """Replay a neutral-only render proxy. Its original probe is only sampled at zero."""
    require(recipe['version'] == PLAN['version'] and recipe['config'] == digest(SPEC),
            'Changed field configuration')
    q, f, groups, eyes = geometry(blob, recipe)
    xy, z = controls(recipe['field'], BASE)
    coarse = warp(q, eyes, xy, z, BASE)
    moved = detail(coarse, warp(eyes, eyes, xy, z, BASE), recipe['detail'])
    p = mapped(recipe, q, inverse=True)
    dest = mapped(recipe, moved, inverse=True)
    doc, b = parse(blob)
    attr = doc['meshes'][0]['primitives'][0]['attributes']
    old = channel(doc, b, attr['NORMAL']).astype(float)
    # Weld UV splits in original object coordinates before rotating authored normals.
    original = channel(doc, b, attr['POSITION'])
    _, ids, rev = np.unique(original, axis=0, return_index=True, return_inverse=True)
    rev = rev.ravel()
    before, after = [normals(v[ids], rev[f]) for v in (p, dest)]
    adj = rotate(before[rev], after[rev], old)
    adj[(q == moved).all(1)] = old[(q == moved).all(1)]
    require(np.allclose(np.linalg.norm(adj, axis=1), 1., atol=.0001), 'Invalid normals')
    doc['asset']['copyright'] = doc['asset'].get('copyright', '') + ' ' + CREDIT
    out = repack(doc, b, {attr['POSITION']: positions(moved, recipe),
                          attr['NORMAL']: adj.astype('<f4')})
    final, tri = mesh(out, recipe['actor'])
    exported = mapped(recipe, final)
    stats = report(q, exported, f, groups)
    require(np.array_equal(f, tri) and safe(stats) and
            np.linalg.norm(moved-exported, axis=1).max() < .0002, 'Neutral export failed')
    return out, exported, stats

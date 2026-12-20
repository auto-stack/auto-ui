"""Bounded F1/M1 contour fit in the frozen V11 camera frame, on V15.2 neutral heads."""
from pathlib import Path
import numpy as np
from scipy.optimize import lsq_linear

from face_v6_finish import area_vector
from face_v6_model import rotate, surface_component
from face_v8_topology import geometric
from face_v12_eye import CHART
from face_v12_projection import (ROWS, edges, mesh, reference, project, matrix, rig,
                                 intersections, score, line_residual)
from mv_measure import read_json, digest
from nose_v5_mesh import parse, channel, repack
from nose_views import CENTRES
from surface import smooth, normalize
from verify import require

SPEC = Path(__file__).with_suffix('.at')
PLAN = read_json(SPEC)
LIMIT = np.array(PLAN['limits_mm'])
ACTORS = ('f1', 'm1')


def inputs(work, k):
    base = work/'face-v15-2-lab/actors'/k
    sources = [base/'final'/(k+'.glb'), base/'hair152'/(k+'.glb'),
               work/'face-v14-lab/actors'/k/'measurement.json']
    for path, name in zip(sources, ('bare', 'styled', 'reference')):
        require(digest(path) == PLAN[k][name], 'Unregistered contour input '+str(path))
    return sources


def fields(p):
    """X and Z fields, in object mm. Preserve the ocular shell and oral contact zone."""
    x, y, z = p.T
    a = abs(x)
    def bell(u, c, w):
        return np.exp(-((u-c)/w)**2)
    def band(u, a, b, c, d):
        return smooth(a, b, u)*smooth(d, c, u)
    side = np.sign(x)*band(y, -92., -58., 57., 84.)*smooth(-113., -69., z)
    lock = 1.-band(a, 8., 15., 46., 57.)*band(y, 10., 21., 53., 66.)
    free = smooth(30., 51., a)*side*lock
    back = smooth(-35., -62., z)
    # Separate rear mandibular breadth from anterior cheek volume.
    width = np.stack([free*bell(y, 46., 22.)*smooth(-55., -29., z),
                      free*bell(y, 16., 17.)*smooth(-55., -30., z),
                      free*bell(y, -14., 18.)*(1.-back),
                      free*bell(y, -37., 23.)*back,
                      side*bell(y, -61., 17.)*band(a, 3., 22., 48., 70.)*smooth(-56., -19., z)], axis=1)
    front = smooth(-95., -45., z)*band(y, -103., -70., 57., 87.)
    midline = smooth(24., 4., a)*lock
    tip = bell(y, -7., 10.)*smooth(-20., -13., y)
    oral = smooth(41., 27., a)*band(y, -64., -48., -20., -9.)
    cheek = bell(a, 39., 22.)*smooth(11., 28., a)*smooth(-70., -30., z)*lock*(1.-oral)
    depth = np.stack([midline*bell(y, 52., 20.), midline*bell(y, 16., 20.)*(1.-tip),
                      midline*tip, cheek*bell(y, -6., 23.), cheek*bell(y, -38., 19.),
                      oral, smooth(46., 25., a)*smooth(-38., -61., y)*(1.-oral)], axis=1)
    return width, depth*front[:, None]


def move(w, params):
    c = np.asarray(params)
    require(c.shape == LIMIT.shape and c.dtype.kind in 'fi' and np.isfinite(c).all()
            and (abs(c) <= LIMIT+1.e-8).all(), 'Invalid face controls')
    return np.stack([w[0] @ c[:5], np.zeros(len(w[0])), w[1] @ c[5:]], axis=1)


def solve(work, k, p, f, archive):
    """Robust linearization of projected boundary errors, no yaw, pose or scale fitting."""
    yaw = archive['calibration']['yaw']
    cameras = []
    for name in ('front', 'angle'+str(yaw), 'profile'):
        view = archive['views'][name]
        r = reference(work, k, view['kind'])
        cameras.append((matrix(k, rig(k, view['angle'])), view['frame'], r, view['kind']))
    # Evaluate only edges near a possible extremum. Recompute all edges in the final audit.
    ids = edges(f[(p[:, 1] > -106.)[f].all(1)])
    keep = np.zeros(len(ids), bool)
    for cam, reg, r, kind in cameras:
        xy = project(p, cam)[0]
        scan = reg[1]+reg[2]*r['u']
        trace = intersections(xy, ids, scan)
        lo, hi = xy[ids, 1].min(1), xy[ids, 1].max(1)
        in_band = (hi >= scan.min()-6.) & (lo <= scan.max()+6.)
        for j in range(2 if kind == 'front' else 1):
            d = xy[:, 0]-np.interp(xy[:, 1], scan, trace[:, j])
            keep |= in_band & (abs(d[ids]).min(1) < 55.)
    vertices, inverse = np.unique(ids[keep], return_inverse=True)
    edge = inverse.reshape(-1, 2)
    base = p[vertices]
    weights = fields(base)
    def evaluate(c):
        v = base+move(weights, c)
        errors = []
        for cam, reg, r, kind in cameras:
            diff, _ = line_residual(project(v, cam)[0], edge, reg, r, kind)
            errors.extend(diff[r['region'] == region].ravel() for region in np.unique(r['region']))
        return np.concatenate(errors)
    prior = np.array(PLAN['prior_mm'])
    ridge = np.diag(PLAN['regularization'])
    c = np.zeros_like(prior)
    start = evaluate(c)
    for _ in range(5):
        r = evaluate(c)
        jac = []
        for i, direction in enumerate(np.eye(len(c))):
            eps = -.06 if c[i] > 0. else .06
            jac.append((evaluate(c+eps*direction)-r)/eps)
        a = np.stack(jac, axis=1)
        wt = np.sqrt(np.minimum(1., 1.25/np.maximum(abs(r), 1.e-8))/45.)
        result = lsq_linear(np.vstack([a*wt[:, None], ridge]), np.r_[wt*(a@c-r), ridge@prior],
                            bounds=(-LIMIT, LIMIT))
        require(result.success, 'Contour solve failed')
        c = np.clip(.78*result.x+.22*c, -LIMIT, LIMIT)
    c = c.round(3)
    return dict(controls_mm=dict(zip(PLAN['axes'], c.tolist())), yaw=yaw, rows=len(start),
                before_pp=float(np.mean(abs(start))), after_pp=float(np.mean(abs(evaluate(c)))),
                config=digest(SPEC), source=PLAN[k]['bare'], actor=k)


def bake(blob, k, recipe):
    require(recipe['actor'] == k and recipe['config'] == digest(SPEC) and
            recipe['source'] == PLAN[k]['bare'] and set(recipe['controls_mm']) == set(PLAN['axes']),
            'Unregistered shape recipe')
    p, f = mesh(blob, k)
    c = [recipe['controls_mm'][axis] for axis in PLAN['axes']]
    shift = move(fields(p), c)
    # Tiny tails should not create new normal deltas or disturb a welded eye rim.
    shift[np.linalg.norm(shift, axis=1) < .0001] = 0.
    length = np.linalg.norm(shift, axis=1)
    require(np.isfinite(length).all() and length.max() <= PLAN['max_shift_mm'], 'Unsafe shift')
    doc, buf = parse(blob)
    pr = doc['meshes'][0]['primitives'][0]
    attr = pr['attributes']
    read = lambda i: channel(doc, buf, i)
    eye = (abs(read(attr['TEXCOORD_0'])-CHART) < .031).all(1)
    require(eye.sum() == 7168 and not shift[eye].any(), 'Globe moved')
    _, unique, weld = surface_component(p, f, 520)
    n = read(attr['NORMAL']).astype(float)
    pos = read(attr['POSITION']).copy()
    pos[length > 0.] = ((p[length > 0.]+shift[length > 0.])*.001+CENTRES[k]).astype('<f4')
    dest = pos.astype(float)*1000.-np.array(CENTRES[k])*1000.
    # Reorient the authored V15.2 shading normals for each individual morph.
    moving = np.zeros(len(p), bool)
    moving[f[(length[f] > 0.).any(1)].ravel()] = True
    moving = np.isin(weld, weld[moving])
    def transformed(src, dst, shade):
        before, after = [geometric(points, f, weld, unique) for points in (src, dst)]
        return rotate(before[moving], after[moving], shade[moving])
    rest = n.copy()
    rest[moving] = transformed(p, dest, n)
    out = {attr['POSITION']: pos, attr['NORMAL']: rest.astype('<f4')}
    for target in pr['targets']:
        delta = read(target['POSITION']).astype(float)*1000.
        idx = target['NORMAL']
        dn = read(idx).copy()
        dn[moving] = transformed(p+delta, dest+delta, normalize(n+dn))-rest[moving]
        out[idx] = dn
    require(all(np.isfinite(a).all() for a in out.values()), 'Invalid shape streams')
    a, b = area_vector(p, f), area_vector(dest, f)
    ratio = np.linalg.norm(b, axis=1)/np.linalg.norm(a, axis=1)
    require(ratio.min() > .62 and ratio.max() < 1.65 and ((a*b).sum(1)>0.).all(), 'Contour foldover')
    return repack(doc, buf, out), dict(max_mm=float(length.max()), changed=int((length>0.).sum()),
                                        area_ratio=[float(ratio.min()), float(ratio.max())],
                                        displacement={name: shift[i].tolist() for name, i in ROWS.items()})

"""V15.5 in-place palpebral arcs, upper fold and infraorbital volumes in mm."""
from pathlib import Path

import numpy as np

from face_v153_lid import (masks, readback, parse, channel, repack, surface_component, socket,
                           TARGETS, UPPER, LOWER, curve, smooth, rotate, geometric)
from mv_measure import read_json
from verify import require


CONFIG = Path(__file__).with_suffix('.at')
LIMITS = dict(arch_mm=1.2, lateral_mm=1.4, medial_mm=1.2, lower_mm=.72,
              fold_mm=.52, roll_mm=.86, trough_mm=.48)
BLINK = TARGETS.index('blink')


def check(cfg):
    require(isinstance(cfg, dict) and set(cfg) == set(LIMITS), 'Invalid lid controls')
    for key, limit in LIMITS.items():
        require(type(cfg[key]) in (float, int) and 0. <= cfg[key] <= limit, 'Invalid '+key)


def bell(x, width):
    return np.exp(-(x/width)**2)


def fields(q, ids, side, cfg):
    """Eyelid margin displacement plus crease, lower roll and oblique tear trough.

    Compute weights on the open head. Keep this parameterization while the
    gaze and mouth targets move, so the roll travels with the skin.
    """
    x, y, z = q[ids].T
    upper, lower = [curve(q, rows[side], x)[:, 1] for rows in (UPPER, LOWER)]
    top = smooth(.10, .90, (y-lower)/np.maximum(.3, upper-lower))
    # The upper apex is slightly medial. The lower apex is slightly temporal.
    crown = cfg['arch_mm']*bell(x+1.15, 6.3)
    temporal = cfg['lateral_mm']*bell(x-8.65, 4.65)
    nasal = cfg['medial_mm']*bell(x+8.35, 4.35)
    lift = top*(crown-temporal+.14*nasal)
    lift += (1.-top)*(nasal+.54*temporal-cfg['lower_mm']*bell(x-1.4, 5.8))
    rim = top*(y-upper)+(1.-top)*(lower-y)
    support = smooth(11.4, 8., abs(x))*smooth(6.5, 10.7, z)
    lift *= support*smooth(9.5, .6, abs(rim))*smooth(1.2, 4.2, upper-lower)
    # Move the two walls together at the temporal corner. Independent offsets
    # there would pinch the canthus when the mouth pulls up in a smile.
    common = -.68*cfg['lateral_mm']*bell(x-11.9, 2.9)
    lift += common*smooth(16.8, 12.8, abs(x))*smooth(9., 2., abs(y))*smooth(3., 8., z)
    # A soft return above the tarsal plate. Start relief beyond the lip.
    a, b = y-upper, lower-y
    upper_fold = 3.3+.7*bell(x, 8.)
    cushion = .53*bell(a-1.6, 1.24)-bell(a-upper_fold, 1.15)
    depth = cfg['fold_mm']*cushion*bell(x-.5, 11.)*smooth(.3, 1.5, a)
    # Lower lid cushion with a diagonal, shallower nasojugal groove.
    roll = 2.15+.65*bell(x, 7.)
    trough = 5.7+.24*x
    depth += (cfg['roll_mm']*bell(b-roll, 1.78)*bell(x-.7, 10.)
              -cfg['trough_mm']*bell(b-trough, 1.67)*bell(x+3.7, 9.6))*smooth(.45, 1.65, b)
    depth *= support*smooth(15.9, 12., abs(y))
    return lift, depth


def apply(q, ids, shift):
    lift, depth = shift
    y, z = q[ids, 1:].T
    # Carry each rim sample around the globe at its own radius. Feather
    # rotation on the more posterior skin and keep the separate relief term.
    dz = np.sqrt(np.maximum(.01, z*z-lift*(2.*y+lift)))-z
    q[ids, 1] += lift
    q[ids, 2] += depth + dz*smooth(4., 8., z)


def profile(q, side):
    x = np.array([-9., 0., 9.])
    u, l = [curve(q, rows[side], x)[:, 1] for rows in (UPPER, LOWER)]
    return dict(gap_mm=(u-l).tolist(), upper_arch_mm=float(u[1]-.5*(u[0]+u[2])),
                lower_arch_mm=float(.5*(l[0]+l[2])-l[1]))


def bake(blob: bytes, k: str, config=None):
    require(k in ('f1', 'm1'), 'Unregistered orbital rig')
    cfg = read_json(CONFIG)[k] if config is None else config
    check(cfg)
    doc, buf = parse(blob)
    pr = doc['meshes'][0]['primitives'][0]
    attr = pr['attributes']
    eye, details = masks(channel(doc, buf, attr['TEXCOORD_0']))
    p, moves, faces, _ = readback(blob, k, names=TARGETS)
    head, unique, weld = surface_component(p, faces, 520)
    old_pos = channel(doc, buf, attr['POSITION'])
    old_norm = channel(doc, buf, attr['NORMAL'])
    groups, diagnostics = [], {}
    for side in (-1, 1):
        chosen = p[:, 0]*side > 0.
        center, radius = socket(p[chosen & eye])
        axis = np.array([side, 1., 1.])
        q = (p-center)*axis
        x, y, z = q.T
        region = np.flatnonzero(head & (abs(x)<19.) & (abs(y)<16.) & (z>1.))
        extras = np.flatnonzero(chosen & details)
        require(len(extras) == 2042 and np.all(np.diff(extras) == 1), 'Unregistered lashes')
        ids = np.r_[region, extras[1872:]]
        groups.append((side, center, axis, ids, fields(q, ids, side, cfg), extras[:1872]))
        diagnostics[str(side)] = dict(center_mm=center.tolist(), radius_mm=radius, before=profile(q, side))

    def deform(src, normals, neutral=False):
        dst = src.copy()
        for side, center, axis, ids, displacement, lashes in groups:
            q = (src-center)*axis
            before = q.copy()
            apply(q, ids, displacement if neutral else fields(q, ids, side, cfg))
            if neutral:
                diagnostics[str(side)]['after'] = profile(q, side)
            for rows, guides in ((lashes[:1272], UPPER), (lashes[1272:], LOWER)):
                ribbon = rows.reshape(-1, 6, 2)
                root = before[ribbon[:, 0]].mean(1)
                # Follow the edge without stretching a lash ribbon.
                delta = curve(q, guides[side], root[:, 0])-curve(before, guides[side], root[:, 0])
                q[ribbon] += delta[:, None, None]
            dst += (q-before)*axis
        n0, n1 = [geometric(v, faces, weld, unique) for v in (src, dst)]
        updated = normals.copy()
        active = (head | details) & (np.linalg.norm(n1-n0, axis=1)>1.e-7)
        updated[active] = rotate(n0[active], n1[active], normals[active])
        return dst-src, updated-normals

    delta, dn = deform(p, old_norm.astype(float), True)
    require(not delta[eye].any() and not dn[eye].any(), 'Eye pose drift')
    rest = np.asarray(old_pos+delta*.001, dtype='<f4')
    normal = np.asarray(old_norm+dn, dtype='<f4')
    changed = np.any(rest != old_pos, axis=1)
    results = {attr['POSITION']: rest, attr['NORMAL']: normal}
    # Account for the exact rounded GLB rest coordinates. Recover the old
    # closed endpoint rather than opening a new blink gap at the seam.
    delta0 = rest.astype(float)-old_pos
    dn0 = normal.astype(float)-old_norm
    for i, target in enumerate(pr['targets']):
        dp, dn = [channel(doc, buf, target[key]) for key in ('POSITION', 'NORMAL')]
        if i == BLINK:
            shift, shade = 0., 0.
        else:
            shift, shade = deform(p+moves[i], old_norm.astype(float)+dn)
        results[target['POSITION']] = np.asarray(dp.astype(float)+(shift*.001-delta0), dtype='<f4')
        results[target['NORMAL']] = np.asarray(dn.astype(float)+(shade-dn0), dtype='<f4')
    out = repack(doc, buf, results)
    return out, dict(controls=cfg, eyes=diagnostics, vertices=int(changed.sum()),
                     max_mm=float(np.linalg.norm(delta, axis=1).max()))

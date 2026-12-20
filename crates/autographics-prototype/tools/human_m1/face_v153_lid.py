"""V15.3 eyelid contact in millimetres. Update blink and gaze morph deltas only."""
from pathlib import Path
import numpy as np

from face_v6_model import rotate, surface_component
from face_v8_eyes import UPPER, LOWER, curve
from face_v8_topology import geometric
from face_v10_check import readback
from face_v11 import TARGETS
from face_v11_eye import socket
from face_v12_eye import CHART
from face_v14_eye import wall
from mv_measure import read_json
from nose_v5_mesh import parse, channel, repack
from surface import smooth
from verify import require

CONFIG = Path(__file__).with_suffix('.at')
LIMITS = dict(roll=(.17, .5), lateral=(0., .35), return_mm=(0., .55), compress=(0., .21), seat=(0., .93),
              inner_mm=(.25, .5), follow=(0., .11), setback_mm=(0., .36))
EDIT = ('blink', 'gaze', 'look_down', 'look_up')


def check(cfg):
    require(isinstance(cfg, dict) and set(cfg) == set(LIMITS), 'Unknown eyelid controls')
    for key, (lo, hi) in LIMITS.items():
        require(type(cfg[key]) in (float, int) and lo <= cfg[key] <= hi, 'Invalid '+key)


def masks(uv):
    eye = (abs(uv-CHART) < .031).all(1)
    detail = (abs(uv[:, 1]-.125) < .001) & (uv[:, 0] > .94) & (uv[:, 0] < .970)
    require(eye.sum() == 7168 and detail.sum() == 4084, 'Unexpected optical topology')
    return eye, detail


def closure(q, ids, side, upper, cfg):
    """Tilt the closing channel so the two walls overlap in projection.

    The seam stays open by microns in 3D. Use a shared shear, not a negative
    vertical gap. At the nasal corner the posterior return rolls upward.
    """
    x, y, z = q[ids].T
    a, b = (curve(q, rows[side], x) for rows in (UPPER, LOWER))
    dy = y-.5*(a[:, 1]+b[:, 1])
    dz = z-.5*(a[:, 2]+b[:, 2])
    center = smooth(9., 7., abs(x))*smooth(1.6, .3, abs(dy))*smooth(1.75, .1, abs(dz))
    seat = -center*cfg['seat']*(upper-.5)*(a[:, 2]-b[:, 2])
    envelope = (smooth(13.7, 11.35, abs(x))*smooth(5., 1., abs(dy))*smooth(-1.4, -.05, dz)
                * smooth(5., 2.5, dz)*smooth(-11.65, -10., x))
    corner = (smooth(2.35, .75, abs(x+11.25))*smooth(3.2, .65, abs(y+2.))
              * smooth(12.8, 9., z)*smooth(4., 7., z))
    # Lateral wall and its posterior return seat against the oblique line of sight.
    rim = (smooth(10., 12.5, x)*smooth(14.8, 13., x)*smooth(4., 1., abs(dy))
           * smooth(4., .85, abs(dz)))
    outer = (smooth(8., 11.8, x)*smooth(17., 14., x)*smooth(11.7, 7., z)
             * smooth(2., 5., z)*smooth(3.8, 1., abs(dy)))
    q[ids, 2] += seat
    q[ids, 1] += (cfg['inner_mm']*corner - cfg['roll']*envelope*(dz+seat)
                  - cfg['compress']*center*dy - cfg['lateral']*rim*dz - cfg['return_mm']*outer)


def follow(q, ids, side, upper, envelope, radius, pole, elevation, cfg):
    """Follow the anterior pole without moving the ocular surface or line of sight."""
    x = q[ids, 0]
    a, b = (curve(q, rows[side], x) for rows in (UPPER, LOWER))
    edge = a*upper[:, None] + b*(1.-upper[:, None])
    crown = .73*np.maximum(0., 1.-np.sum((edge[:, :2]-pole[:2])**2, axis=1)/36.)
    over = np.maximum(0., np.linalg.norm(edge, axis=1)-radius-crown-.82)
    scale = envelope*smooth(11., 6., abs(x))
    q[ids, 2] -= scale*cfg['setback_mm']*np.tanh(over/.56)
    q[ids, 1] += scale*cfg['follow']*elevation*(1.-.94*upper)


def anchor(q, original, lashes, side):
    for ids, rows in ((lashes[:1272], UPPER), (lashes[1272:], LOWER)):
        ribbons = ids.reshape(-1, 6, 2)
        x = original[ribbons[:, 0], 0].mean(1)
        shift = curve(q, rows[side], x)-curve(original, rows[side], x)
        q[ribbons] += shift[:, None, None, :]


def bake(blob: bytes, k: str, config=None):
    require(k in ('f1', 'm1'), 'Expected registered F1 or M1')
    cfg = read_json(CONFIG)[k] if config is None else config
    check(cfg)
    d, buf = parse(blob)
    pr = d['meshes'][0]['primitives'][0]
    require(d['materials'][0]['extras'].get('age_cornea_v2') is True, 'Expected V15.2 ocular material')
    uv = channel(d, buf, pr['attributes']['TEXCOORD_0'])
    eye, detail = masks(uv)
    n = channel(d, buf, pr['attributes']['NORMAL']).astype(float)
    p, moves, faces, _ = readback(blob, k, names=TARGETS)
    head, unique, weld = surface_component(p, faces, 520)
    rims, streams = [], {}
    stats = dict(controls=cfg, targets={})
    for side in (-1, 1):
        sign = p[:, 0]*side > 0.
        globe = sign & eye
        c, r = socket(p[globe])
        axis = np.array([side, 1., 1.])
        opened = (p-c)*axis
        x, y, z = opened.T
        pole = globe & (z > 0.) & (np.linalg.norm(uv-CHART, axis=1) < 2.e-5)
        extras = np.flatnonzero(sign & detail)
        require(pole.sum() == 64 and len(extras) == 2042 and np.all(np.diff(extras) == 1)
                and np.allclose(uv[extras[:1872]], [.947, .125])
                and np.allclose(uv[extras[1872:]], [.962, .125]), 'Unregistered optical details')
        skin = np.flatnonzero(head & (abs(x)<23.) & (abs(y)<18.) & (z>1.))
        ids = np.r_[skin, extras[1872:]]
        upper, fall = wall(opened, ids, side)
        rims.append((side, c, axis, ids, upper, fall, r, extras[:1872], pole, opened[pole, 1].mean()))

    for name in EDIT:
        idx = TARGETS.index(name)
        src = p + moves[idx]
        dest = src.copy()
        for side, c, axis, ids, upper, fall, radius, lashes, pole, rest_y in rims:
            q = (src-c)*axis
            old = q.copy()
            if name == 'blink':
                closure(q, ids, side, upper, cfg)
            else:
                tip = q[pole].mean(0)
                follow(q, ids, side, upper, fall, radius, tip, tip[1]-rest_y, cfg)
            anchor(q, old, lashes, side)
            dest += (q-old)*axis
        target = pr['targets'][idx]
        dp, dn = [channel(d, buf, target[key]).copy() for key in ('POSITION', 'NORMAL')]
        shift = dest-src
        touched = np.linalg.norm(shift, axis=1) > 1.e-7
        require(not np.any(touched & (eye | ~(head | detail))), 'Globe or unrelated vertex moved')
        dp[touched] += (shift[touched]*.001).astype('<f4')
        previous = geometric(src, faces, weld, unique)
        final = geometric(dest, faces, weld, unique)
        affected = (head | detail) & (np.linalg.norm(previous-final, axis=1) > 1.e-6)
        dn[affected] = rotate(previous[affected], final[affected], (n+dn)[affected])-n[affected]
        require(np.isfinite(dp).all() and np.isfinite(dn).all(), 'Invalid lid correction')
        streams[target['POSITION']] = dp
        streams[target['NORMAL']] = dn
        stats['targets'][name] = dict(vertices=int(touched.sum()), normals=int(affected.sum()),
                                      max_shift_mm=float(np.linalg.norm(shift, axis=1).max()))
    return repack(d, buf, streams), stats

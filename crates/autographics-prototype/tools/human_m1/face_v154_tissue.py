"""Local soft-tissue relief on the V15.3 neutral surface. No scan or reference-image input."""
from hashlib import sha256
from pathlib import Path

import numpy as np
from scipy.ndimage import gaussian_filter, map_coordinates

from face_v6_finish import area_vector
from face_v6_model import rotate, surface_component
from face_v8_calibration import raster
from face_v8_topology import geometric
from face_v10_motion import marks
from face_v12_projection import mesh
from mv_measure import read_json, digest
from nose_v5_mesh import parse, channel, repack
from surface import normalize, smooth
from verify import require

SPEC = Path(__file__).with_suffix('.at')
PLAN = read_json(SPEC)


def relief(p, f, skin, k):
    """Projective curvature fairing and local lobes, centred on each actor's landmarks."""
    cfg = PLAN[k]
    ids = marks()
    x, y, z = (p-p[ids['tip']]).T
    a = abs(x)
    def landmark(name):
        left, right = (ids[name+'_'+side] for side in ('neg','pos'))
        return .5*(a[left]+a[right]), .5*(y[left]+y[right])
    ax, ay = landmark('alar_outer')
    mx, my = landmark('mouth_corner')
    ex, ey = landmark('inner_eye')
    def bell(u, scale):
        return np.exp(-(u/scale)**2)
    def band(u, start, lo, hi, stop):
        return smooth(start, lo, u)*smooth(stop, hi, u)

    # Fit smooth support from the outermost visible layer, then sample the same
    # continuous displacement at UV duplicates. Keep nasal and oral cavities fixed.
    depth = raster(p-p[ids['tip']], f, 65)[:, :, 2]
    finite = np.isfinite(depth)
    low = gaussian_filter(np.where(finite, depth, 0.), PLAN['sigma_mm'])
    low /= np.maximum(.01, gaussian_filter(finite.astype(float), PLAN['sigma_mm']))
    sample = lambda grid: map_coordinates(grid, [y+65., x+65.], order=1, cval=0.)
    residual = sample(np.where(finite, low-depth, 0.))
    envelope = (skin*smooth(-48., -34., z)*band(y, my-11., my-4., ey-19., ey-12.)
                *band(a, ax-4., ax+1., 35., 48.))
    mouth = smooth(mx+.5, mx+5., a)
    envelope *= (1.-band(y, my-12., my-8., my+6., my+14.)*(1.-mouth))

    # The upper crease approaches the ala obliquely. The lower end fades out
    # lateral to the commissure, so the lip contact seam remains untouched.
    t = np.clip((y-ay)/(my-ay), 0., 1.)
    fold_x = ax+1.2+(mx+3.4-ax)*t+1.65*np.sin(t*np.pi)
    fold = bell(a-fold_x, 3.5)*bell(y-(ay+my)*.5, 12.)
    wing = bell(a-ax-.7, 5.6)*bell(y-ay+1., 6.7)
    corner = bell(a-mx-5.4, 4.3)*bell(y-my+1.9, 4.8)
    trough_y = ey-13.-.44*(a-ex)
    trough = bell(y-trough_y, 7.6)*bell(a-ex-6., 10.)
    malar = bell(a-ex-15., 9.7)*bell(y-ay-10., 8.5)
    # Restore cheek fullness lost to the curvature pass and the fold.
    buccal = bell(a-mx-12., 9.)*bell(y-(ay+my)*.5, 10.)
    w = np.clip(.36+.54*corner+.3*wing+.18*fold, 0., .92)
    fair = .60*np.tanh(residual/.60)*w
    raw = (fair - cfg['alar_mm']*wing - cfg['fold_mm']*fold + cfg['corner_mm']*corner
           - cfg['trough_mm']*trough + cfg['malar_mm']*malar + cfg['buccal_mm']*buccal)
    dz = raw*envelope
    dz[abs(dz) < .0001] = 0.
    return dz


def bake(blob, k):
    require(k in ('f1', 'm1') and sha256(blob).hexdigest() == PLAN[k]['source'],
            'Need the frozen V15.3 bare model')
    doc, buf = parse(blob)
    p, f = mesh(blob, k)
    skin, unique, weld = surface_component(p, f, 520)
    dz = relief(p, f, skin, k)
    fixed = [i for key,i in marks().items() if key.startswith(('tip','mouth','lip','upper','lower','inner','outer'))]
    require(np.isfinite(dz).all() and 0. < abs(dz).max() <= PLAN['max_depth_mm']
            and not dz[~skin].any() and not dz[fixed].any(), 'Unsafe tissue motion')
    pr = doc['meshes'][0]['primitives'][0]
    attr = pr['attributes']
    read = lambda i: channel(doc, buf, i)
    pos = read(attr['POSITION']).copy()
    pos[:, 2] = pos[:, 2].astype(float)+dz*.001
    dest = p+(pos.astype(float)-read(attr['POSITION']))*1000.
    moving = np.zeros(len(p), bool)
    moving[f[(dz[f] != 0.).any(1)].ravel()] = True
    moving = np.isin(weld, weld[moving])
    require(not moving[~skin].any(), 'Tissue touches internal insert')
    subset = f[moving[f].any(1)]
    area_range = []
    def transformed(src, dst, shade):
        before, after = [geometric(points, f, weld, unique) for points in (src, dst)]
        a, b = (area_vector(points, subset) for points in (src, dst))
        ratio = np.linalg.norm(b, axis=1)/np.linalg.norm(a, axis=1)
        require(ratio.min() > .65 and ratio.max() < 1.5 and ((a*b).sum(1)>0.).all(),
                'Soft tissue foldover')
        area_range.append((float(ratio.min()),float(ratio.max())))
        return rotate(before[moving], after[moving], shade[moving])
    n = read(attr['NORMAL']).astype(float)
    rest = n.copy()
    rest[moving] = transformed(p, dest, n)
    out = {attr['POSITION']: pos, attr['NORMAL']: rest.astype('<f4')}
    require(len(pr['targets']) == 13, 'Changed expression set')
    for target in pr['targets']:
        delta = read(target['POSITION']).astype(float)*1000.
        idx = target['NORMAL']
        dn = read(idx).copy()
        dn[moving] = transformed(p+delta, dest+delta, normalize(n+dn))-rest[moving]
        out[idx] = dn
    require(all(np.isfinite(a).all() for a in out.values()), 'Nonfinite tissue streams')
    return repack(doc, buf, out), dict(actor=k, source=PLAN[k]['source'], config=digest(SPEC),
        changed=int((dz!=0.).sum()), max_mm=float(abs(dz).max()),
        signed_mm=[float(dz.min()),float(dz.max())],
        area_ratio=[min(v[0] for v in area_range),max(v[1] for v in area_range)], poses=len(area_range))

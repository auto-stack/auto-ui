"""V15.6 orbital arc adjustment on registered V15.5 animation geometry."""
from pathlib import Path

import numpy as np
from scipy.spatial import cKDTree

from face_v155_lid import (BLINK, TARGETS, UPPER, LOWER, bell, channel, curve,
                           geometric, masks, parse, profile, readback, repack,
                           rotate, smooth, socket, surface_component)
from face_v12_eye import CHART
from mv_measure import read_json
from verify import require

CONFIG = Path(__file__).with_suffix('.at')
LIMITS = dict(seat_mm=.85, slope_mm=.65, narrow_mm=.75, taper=.55,
              roll_mm=.5, seal=.55, tracking=.14)


def check(cfg):
    require(isinstance(cfg, dict) and set(cfg)==set(LIMITS), 'Invalid lid controls')
    for name, limit in LIMITS.items():
        require(type(cfg[name]) in (int,float) and 0. <= cfg[name] <= limit, 'Unsafe '+name)


def closure(points, gain):
    """Tilt the contact channel only at the outer return.

    In the temporal wall, a shallow seam can be occluded head-on and visible
    at yaw. Shear the two walls together along their local depth instead of
    driving the opposing rims through each other.
    """
    x,y,z=points.T
    support=bell(x-12.5,2.5)*bell(y+.2,2.5)*bell(z-7.8,3.)
    support*=smooth(17.,15.,abs(x))*smooth(8.,5.,abs(y))*smooth(1.5,4.,z)
    return -gain*support*.65*(x-12.7+z-7.8)


def shift(q,ids,side,cfg,gaze):
    x,y,z=q[ids].T
    upper,lower=[curve(q,rows[side],x)[:,1] for rows in (UPPER,LOWER)]
    opening=upper-lower
    top=smooth(.12,.88,(y-lower)/np.maximum(.38,opening))
    # Move the upper margin over the anterior pole, taper the outer third
    # and grade the lower contour up toward the temporal corner.
    mid=.5*(upper+lower)
    rim=(y-upper)*top+(lower-y)*(1.-top)
    mask=smooth(17.5,13.6,abs(x))*smooth(13.,7.,abs(y))*smooth(3.5,8.,z)
    around=smooth(9.,.85,abs(rim))*mask
    temporal=bell(x-11.4,4.4)
    nasal=bell(x+10.7,4.6)
    dx=cfg['narrow_mm']*(.84*nasal-temporal)*around
    slide=bell(x,9.3)*smooth(2.,5.,opening)
    dx+=gaze[0]*cfg['tracking']*around*slide
    drop=cfg['seat_mm']*top*bell(x+1.,7.6)*smooth(1.,4.,opening)
    tilt=cfg['slope_mm']*(.84*temporal-.76*nasal)
    taper=cfg['taper']*temporal*np.clip(y-mid,-2.1,2.1)
    dy=around*(tilt-drop-taper+.45*cfg['tracking']*gaze[1]*slide)
    # Soften the strongly outlined former lower roll and restore gentle
    # support below the lid. Keep the rim itself on its original radius.
    b=lower-y
    pad=smooth(.25,1.4,b)*mask
    relief=cfg['roll_mm']*pad*(.75*bell(b-5.8-.14*x,2.8)*bell(x+2.,9.7)
                              -.71*bell(b-2.5,1.82)*bell(x,10.))
    return dx,dy,relief


def apply(q,ids,xyz):
    dx,dy,relief=xyz
    x,y,z=q[ids].T
    dz=np.sqrt(np.maximum(.01,z*z-dx*(2.*x+dx)-dy*(2.*y+dy)))-z
    q[ids]+=np.column_stack([dx,dy,relief+dz*smooth(5.,9.,z)])


def follow_lashes(q,before,skin,side,lashes):
    """Transport each ribbon by the best rigid motion of nearby skin.

    Anchor at the actual surface around its root, not the more anterior rim
    guide. Evaluate on every expression so the hair follows the fold.
    """
    tree=cKDTree(before[skin])
    for rows in (lashes[:1272],lashes[1272:]):
        ribbon=rows.reshape(-1,6,2)
        root=before[ribbon[:,0]].mean(1)
        distance,nearest=tree.query(root,k=10)
        neighbors=skin[nearest]
        weights=1./(.04+distance**2)
        weights/=weights.sum(1,keepdims=True)
        a,b=before[neighbors],q[neighbors]
        x,y=[np.einsum('ij,ijk->ik',weights,p) for p in (a,b)]
        cov=np.einsum('ij,ijk,ijl->ikl',weights,a-x[:,None],b-y[:,None])
        u,_,v=np.linalg.svd(cov)
        u[:,:,2]*=np.sign(np.linalg.det(u@v))[:,None]
        move=u@v
        q[ribbon]=np.einsum('ijkl,ilm->ijkm',before[ribbon]-x[:,None,None],move)+y[:,None,None]


def bake(blob: bytes, k: str, config=None):
    require(k in ('f1', 'm1'), 'Unregistered orbital rig')
    cfg = read_json(CONFIG)[k] if config is None else config
    check(cfg)
    doc, buf = parse(blob)
    pr = doc['meshes'][0]['primitives'][0]
    attr = pr['attributes']
    uv=channel(doc, buf, attr['TEXCOORD_0'])
    eye, details = masks(uv)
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
        pole=chosen & eye & (z>0) & (np.linalg.norm(uv-CHART,axis=1)<2.e-5)
        require(pole.sum()==64, 'Missing corneal apex')
        groups.append((side, center, axis, ids, pole, extras[:1872]))
        diagnostics[str(side)] = dict(center_mm=center.tolist(), radius_mm=radius, before=profile(q, side))

    def deform(src, normals, neutral=False, closed=False):
        dst = src.copy()
        for side, center, axis, ids, pole, lashes in groups:
            q = (src-center)*axis
            before = q.copy()
            if closed:
                q[ids,1]+=closure(q[ids],cfg['seal'])
            else:
                gaze=((src[pole]-p[pole])*axis).mean(0)
                apply(q,ids,shift(q,ids,side,cfg,gaze))
            if neutral:
                diagnostics[str(side)]['after'] = profile(q,side)
            follow_lashes(q,before,ids[:-170],side,lashes)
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
    # Convert absolute target corrections to the rounded new rest frame.
    delta0 = rest.astype(float)-old_pos
    dn0 = normal.astype(float)-old_norm
    for i, target in enumerate(pr['targets']):
        dp, dn = [channel(doc, buf, target[key]) for key in ('POSITION', 'NORMAL')]
        offset,shade=deform(p+moves[i],old_norm.astype(float)+dn,closed=(i==BLINK))
        results[target['POSITION']] = np.asarray(dp.astype(float)+(offset*.001-delta0), dtype='<f4')
        results[target['NORMAL']] = np.asarray(dn.astype(float)+(shade-dn0), dtype='<f4')
    out = repack(doc, buf, results)
    return out, dict(controls=cfg, eyes=diagnostics, vertices=int(changed.sum()),
                     max_mm=float(np.linalg.norm(delta, axis=1).max()),
                     max_xyz_mm=abs(delta).max(0).tolist())

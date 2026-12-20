"""Photographic material controls on fixed AGE V14 topology, UVs and gaze."""
import numpy as np
from scipy.ndimage import gaussian_filter
from scipy.spatial import cKDTree

from face_v6_model import surface_component
from face_v11_skin import local_chart, read_texture, texture, X0, Y0, H, W
from face_v12_projection import mesh, ROWS
from face_v152_eye import bake as eyes
from face_v152_runtime import PLAN
from mv_measure import read_json
from nose_v5_mesh import parse, channel, repack
from surface import smooth
from verify import require

CHANNELS = ('pigment', 'relief', 'film', 'eyes')


def check(config):
    require(isinstance(config, dict) and set(config) == {'pigment', 'relief', 'film', 'detail'} and
            all(type(v) in (int, float) and 0. <= v <= 1. for v in config.values()),
            'Expected finite skin controls in [0, 1]')


def regions(xyz, anchors):
    """Attached to the neutral landmarks. Never use a light, camera or rendered pixel."""
    x, y, z = np.moveaxis(xyz, -1, 0)
    a = abs(x)
    eye, ala, lip, tip = anchors
    h = y-eye[1]
    bridge = y-tip[1]
    def field(center, level, w, length):
        return np.exp(-((a-center)/w)**2 - (level/length)**2)
    cover = smooth(68., 49., a)*smooth(-69., -35., z)*smooth(-60., -36., y)*smooth(117., 79., y)
    cover *= 1.-smooth(32., 23., a)*smooth(20., 9., abs(y-lip[1]))
    # Reserve the palpebral rim and subnasal openings.
    cover *= 1.-smooth(18., 12., abs(a-eye[0]))*smooth(6., 3.8, abs(h))
    cover *= 1.-smooth(ala[0]+3., ala[0]-4., a)*smooth(-.5, -5., bridge)
    lower = field(eye[0], h+9.8, 16., 7.6)
    arch = field(eye[0], h-10., 21., 8.5)
    tear = field(eye[0]-13., h+5., 9., 11.)
    cheek = field(38., h+25., 19., 19.)
    mid = field(ala[0]-1., bridge-18., 13., 16.)
    nose = field(0., bridge-17., 9., 21.)
    return cover, lower, arch, tear, cheek, mid, nose


def broad_normals(points, normal, weight):
    """Density-balanced bilateral filtering of macro normals on the head.

    Coalesce dense support loops in 1.35 mm voxels. Reject mismatched normals
    and tissue on the opposite side of a crease. Keep tangent pore detail.
    """
    active = weight > .001
    p, n = points[active], normal[active]
    require(len(p) > 200 and np.isfinite(n).all(), 'Insufficient facial coverage')
    _, index = np.unique(np.rint(p/1.35).astype(int), axis=0, return_inverse=True)
    index = index.ravel()
    count = np.bincount(index)
    def mean(v):
        return np.stack([np.bincount(index, weights=c)/count for c in v.T], axis=1)
    position, direction = mean(p), mean(n)
    tree = cKDTree(position)
    result = normal.copy()
    ids = np.flatnonzero(active)
    for i in range(0, len(ids), 2048):
        rows = ids[i:i+2048]
        dist, j = tree.query(points[rows], k=min(96, len(position)))
        axis = normal[rows, None]
        projected = np.sum((position[j]-points[rows, None])*axis, axis=2)
        align = np.sum(direction[j]*axis, axis=2)
        w = np.exp(-.5*((dist/3.6)**2 + (projected/1.5)**2))*smooth(.52, .91, align)
        den = np.maximum(w.sum(1, keepdims=True), 1.e-8)
        target = (w[..., None]*direction[j]).sum(1)/den
        delta = target-normal[rows]
        gain = np.minimum(weight[rows, None], .118/np.maximum(np.linalg.norm(delta, axis=1, keepdims=True), 1.e-7))
        corrected = normal[rows]+gain*delta
        result[rows] = corrected/np.linalg.norm(corrected, axis=1, keepdims=True)
    return result


def transfer_normal(old, new, v):
    """Apply the same orthogonal transform to each morph's normal delta."""
    axis = np.cross(old, new)
    tang = np.cross(axis, v)
    return v + tang + np.cross(axis, tang)/(1.+(old*new).sum(1, keepdims=True))


def tone(colour, weights, gain, *, preserve_orbit=False):
    cover, lower, arch, tear, cheek, mid, nose = weights
    # Lift the painted periocular trough, reduce the uniform red cheek wash.
    orbital = .39*lower + .105*arch + .21*tear
    if preserve_orbit:
        # Calibrated heads already carry the photo-based colour gain.
        orbital = np.zeros_like(orbital)
    tint = orbital[:, None]*[.92, 1.07, 1.05]
    tint += cheek[:, None]*[-.078, .057, .021] + mid[:, None]*[.04, .076, .045]
    tint += nose[:, None]*[-.011, .008, .003]
    return np.clip(colour*(1.+gain*cover[:, None]*tint), 0., 1.)


def pigment_detail(alb, xyz, valid, anchors, gain):
    """Carry existing pore and pigment frequencies through the softer specular film."""
    cover, lower, arch, _, cheek, mid, nose = regions(xyz, anchors)
    patch = alb[Y0:Y0+H, X0:X0+W, :3]
    old = patch.astype(float)
    luma = old @ [.2126, .7152, .0722]
    fine = gaussian_filter(luma, .42) - gaussian_filter(luma, 1.8)
    midtone = gaussian_filter(luma, 1.8) - gaussian_filter(luma, 5.)
    zone = valid*cover*np.clip(.4 + .72*cheek + .30*mid - .13*lower - .22*arch - .2*nose, 0., 1.)
    # Bounded local contrast. No random spots or new photographic marks.
    shift = gain*zone*8.*np.tanh((.99*fine+.36*midtone)/8.)
    patch[:] = np.rint(old + shift[..., None]*[.89, 1., 1.04]).clip(0, 255)
    return int(np.any(old != patch, axis=2).sum())


def film_layer(orm, alb, xyz, valid, anchors, gain):
    cover, lower, arch, tear, cheek, mid, nose = regions(xyz, anchors)
    yy, xx = np.indices((H//2, W//2))
    seam = ((xx+X0//2 >= 913) & (xx+X0//2 <= 953) &
            (yy+Y0//2 >= 493) & (yy+Y0//2 <= 565))
    slot = orm[Y0//2:(Y0+H)//2, X0//2:(X0+W)//2]
    old = slot.copy()
    def reduce(v):
        return v.reshape(H//2, 2, W//2, 2).mean((1, 3))
    w = gain*reduce(cover*valid)
    w[seam | (old[..., 3] == 0)] = 0.
    # Broaden the nasal lobe. Vary roughness at the scale of existing skin
    # texture without transferring photographed highlights into the albedo.
    base = alb[Y0:Y0+H, X0:X0+W, 1].astype(float)
    fine = np.tanh((base-gaussian_filter(base, 1.65))/3.)
    orbit = np.minimum(1., lower + arch + .6*tear)
    rough = .687 - .061*nose - .03*cheek + .045*orbit + .037*fine
    thin = .275 + .16*cheek + .12*mid + .16*orbit
    scatter = .70 + .145*cheek - .12*nose + .065*mid - .08*orbit
    for index, values in enumerate((rough, thin, scatter), 1):
        slot[..., index] = np.rint(slot[..., index]*(1.-w)+255.*reduce(values)*w).clip(0, 255)
    require(np.array_equal(slot[seam], old[seam]) and np.array_equal(slot[..., 0], old[..., 0]),
            'Contact or occlusion changed')
    return int(np.count_nonzero(np.any(slot != old, axis=2)))


def bake(blob, k, config=None, *, channels=CHANNELS, preserve_orbit=False):
    require(type(preserve_orbit) is bool, 'Expected a boolean orbit policy')
    require(k in ('f1', 'm1') and channels and set(channels) <= set(CHANNELS), 'Unknown material mode')
    cfg = read_json(PLAN)['skin'][k] if config is None else config
    check(cfg)
    if set(channels) == {'eyes'}:
        out, eye = eyes(blob, k)
        return out, dict(eyes=eye)
    doc, data = parse(blob)
    mat, = doc['materials']
    require(mat['name'] == 'AGE_V14_dermis' and mat['extras'].get('age_dermis_v1') and
            not mat['extras'].get('age_cornea_v2'), 'Expected V14 base material')
    pr = doc['meshes'][0]['primitives'][0]
    a = pr['attributes']
    p, f = mesh(blob, k)
    skin, _, _ = surface_component(p, f, 520)
    uv = channel(doc, data, a['TEXCOORD_0']).astype(float)
    eye = (p[ROWS['outer_r']]+p[ROWS['inner_r']])*.5
    anchors = eye, p[ROWS['ala_r']], p[ROWS['seam']], p[ROWS['tip']]
    weights = regions(p, anchors)
    cover, lower, arch, tear, cheek, mid, nose = weights
    cover *= skin
    stats, streams = {}, {}
    if 'pigment' in channels:
        colours = channel(doc, data, a['COLOR_0'])
        new = tone(colours, weights, cfg['pigment'], preserve_orbit=preserve_orbit).astype('<f4')
        if preserve_orbit:
            stats['preserve_orbit'] = True
        require(np.array_equal(new[~skin], colours[~skin]), 'Non-skin changed')
        streams[a['COLOR_0']] = new
        stats['coloured_vertices'] = int(np.any(new != colours, axis=1).sum())
    if 'relief' in channels:
        n = channel(doc, data, a['NORMAL']).astype(float)
        band = (.92*lower + .54*arch + .6*tear + .47*cheek + .96*mid + .53*nose)
        field = cfg['relief']*np.minimum(1., band)*cover*smooth(.05, .56, n[:, 2])
        result = broad_normals(p, n, field)
        active = np.linalg.norm(result-n, axis=1) > 1.e-7
        stats['normal_vertices'] = int(active.sum())
        stats['max_turn_deg'] = float(np.degrees(2.*np.arcsin(np.max(np.linalg.norm(result-n, axis=1))*.5)))
        require(stats['max_turn_deg'] < 7. and not (active & ~skin).any(), 'Normal outside bounds')
        streams[a['NORMAL']] = result.astype('<f4')
        for target in pr['targets']:
            idx = target['NORMAL']
            dn = channel(doc, data, idx).copy()
            dn[active] = transfer_normal(n[active], result[active], dn[active])
            streams[idx] = dn
        # Preserve the original pore map. Adjust only its tangent-space amplitude.
        mat['normalTexture']['scale'] *= cfg['detail']
    if {'film', 'pigment'} & set(channels):
        chart = local_chart(p, skin, uv)
        alb = read_texture(doc, data, 2)
        if 'film' in channels:
            orm = read_texture(doc, data, 0)
            stats['film_texels'] = film_layer(orm, alb, *chart, anchors, cfg['film'])
            data = texture(doc, data, 0, orm)
        if 'pigment' in channels:
            stats['pigment_texels'] = pigment_detail(alb, *chart, anchors, cfg['pigment'])
            data = texture(doc, data, 2, alb)
    mat['name'] = 'AGE_V152_dermis'
    out = repack(doc, data, streams)
    if 'eyes' in channels:
        out, stats['eyes'] = eyes(out, k)
    return out, stats

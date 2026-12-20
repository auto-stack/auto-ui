"""V15.5 groom, inherited V15.4 guide field and isolated hair atlas.

All guide distances are local millimetres. Matched replays V15.4 styled
optics on top of the input atlas, without depending on frozen captures.
"""
from pathlib import Path

import numpy as np
from scipy.ndimage import gaussian_filter

from face_v10_hair import TILE
from face_v11_hair import tile, chart, unit, normal, P
from face_v11_skin import read_texture, texture
from face_v12_hair import seed, crown, flanks
from face_v153_hair import mantle, brow, follicles
from face_v154_hair import (Scalp as PreviousScalp, Layers as PreviousLayers, divide,
                            temples, lower_knot, check as previous_check, fiber as previous_fiber)
from mv_measure import read_json
from nose_v5_mesh import parse, channel, repack
from nose_views import CENTRES
from surface import smooth
from verify import require

SPEC = Path(__file__).with_suffix('.at')
EXTRA = dict(crest_mm=(0., 15.), rim_mm=(1., 9.), fade=(0., 1.))


def check(cfg):
    require(isinstance(cfg, dict) and set(EXTRA) <= cfg.keys(), 'Missing V15.5 guide controls')
    previous_check({k: v for k, v in cfg.items() if k not in EXTRA})
    for k, (a, b) in EXTRA.items():
        require(type(cfg[k]) in (float, int) and a <= cfg[k] <= b, 'Invalid guide '+k)


class Scalp(PreviousScalp):
    def divide(self, u):
        d = super().divide(u)
        d[..., 0] += (.011*np.sin(79.*u+.71)+.005*np.sin(193.*u)+.016*np.sin(22.*u+.14))
        return unit(d)

    def depth(self, d):
        # A high, off-centre crest rolled over the longer side. Depress
        # the trough and then angle the shorter side away from it.
        x, y, z = np.moveaxis(d, -1, 0)
        base = super().depth(d)
        curl = (.61*np.sin(16.*x+12.*z)+.39*np.sin(26.*z-3.7*x))
        a = np.abs(np.arctan2(x, z))
        lift = smooth(.51, .91, y)*smooth(-.42, .24, z)
        loft = (.75+.39*np.cos(4.2*x+.84)+.25*curl)*lift
        loft *= 1.-.51*np.exp(-((x-self.c['part']*.82)/.085)**2)
        cover = smooth(1.33, 1.76, a)*smooth(2.6, 2.31, a)*smooth(59., 16., self.margin(d))
        return base+self.c['crest_mm']*loft+(1.87 if self.female else 3.25)*cover


class Layers(PreviousLayers):
    def part(self, p, f, n, dye, uv, name):
        s = self.s
        ray = unit(p-s.center)
        a = np.arctan2(ray[:, 0], ray[:, 2])
        m = s.margin(ray)
        if name in ('comb', 'scalp', 'temple'):
            # Roll the undercoat away from the hairline at different
            # depths, letting the graduated fringe touch skin first.
            margin = smooth(13., -2., m)*smooth(1.53, .92, abs(a))
            wav = .5*np.sin(34.*a)+.26*np.cos(49.*a)
            p = p-ray*((1.75+wav)*margin)[:, None]
        if name == 'scalp' and not s.female:
            gain = smooth(.28, .58, -a)*smooth(1.15, .96, -a)*smooth(36., 10., m)
            p = p+ray*(3.3*gain)[:, None]
        if name in ('temple_base', 'taper'):
            # Broaden the root and turn the point towards the ear.
            amt = smooth(75., 30., p[:, 1])
            p = p+ray*(amt*1.56)[:, None]
            p[:, 2] -= amt*4.5
        if name in ('temple_locks', 'temple_filaments', 'temple_veil'):
            along = smooth(1.46, 1.93, abs(a))*smooth(2.73, 2.39, abs(a))
            p = p-ray*(along*2.8*smooth(42., 7., m))[:, None]
        super().part(p, f, n, dye, uv, name)
        points, _, normals, pigment, _ = self.parts[-1]
        if name in ('comb', 'scalp', 'temple', 'temple_base'):
            phase = smooth(12., 1., m)
            pigment[:] += phase[:, None] * [.27, .162, .11]
            normals[:] = unit(.74*normals+.26*ray)

    def ribbon(self, tracks, guides, width, relief, dye, name, cols=3):
        s = self.s
        if name == 'tendrils':
            # Replaced below by staggered arcs tucked into the temple.
            return
        if name in ('part', 'parting'):
            a = np.linspace(0., 1., tracks.shape[1])[None, :]
            if name == 'part':
                width = width*(.83+.35*np.cos(63.*a+.5)+.15*np.cos(117.*a))
                tracks = tracks+guides*(.31*np.sin(78.*a)-.17)[..., None]
            else:
                tracks = tracks+guides*(1.1*np.sin(P*a))[..., None]
        if name in ('locks', 'filaments', 'forelock'):
            # A few higher free arcs run across part of the crest.
            t = np.linspace(.0, 1., tracks.shape[1])[None, :]
            idx = np.arange(len(tracks))[:, None]
            twist = np.sin(2.84*idx+7.6*t)
            spread = (1.38+1.98*twist)*np.sin(P*t)**.81
            tracks = tracks+guides*(spread*(.39 if s.female else .69))[..., None]
        super().ribbon(tracks, guides, width, relief, dye, name, cols)
        if name in ('taper', 'follicles', 'strays', 'wisps', 'parting', 'tendrils_wisp'):
            pts, _, _, col, _ = self.parts[-1]
            d = unit(pts-s.center)
            fade = smooth(11., -3., s.margin(d))
            col[:] += s.c['fade']*fade[:, None]*[.59, .342, .255]
        if name in ('rim', 'tendrils_wisp', 'taper', 'follicles'):
            # Sample a small, constant patch for subpixel roots. Otherwise
            # the mip footprint of one thin ribbon spans unrelated islands.
            self.parts[-1][4][:] = chart(.077, .027)
            if name == 'taper':
                self.parts[-1][3][:] *= .31 if not s.female else .56
            if name == 'follicles':
                self.parts[-1][3][:] *= .72


def fringe(h, sign):
    """Two densities of velvet fibres with growing root-to-crown bias."""
    s = h.s
    r = seed(h, sign, 311)
    n = 177 if h.full else 65
    m = 15 if h.full else 9
    u = (np.arange(n)[:, None]+r.random((n, 1)))/n
    a = sign*(1.17*u+.004)
    t = np.linspace(.0, 1., m)[None, :]
    ang = a+sign*(.074+.137*u)*t+.027*np.sin(P*t)*np.sin(63.*u)
    stagger = s.c['rim_mm']*(.14*np.sin(32.*u)+.42*r.random(u.shape)-.22)
    reach = r.uniform(8.3, 16.8, u.shape)
    inc = s.hairline(a)+(stagger*(1.-t)-reach*t)/90.
    rays = normal(ang, inc)
    line = s.surface(rays, np.sin(P*t)*r.uniform(.55, 1.51, u.shape)-.76*t**2-1.17*(1.-t))
    w = r.uniform(.077, .153, u.shape)*(.08+np.sin(P*t)**.71)
    h.ribbon(line, rays, w, .09*w, r.uniform(.91, 1.28, u.shape), 'rim', 2)
    c = h.parts[-1][3].reshape(n, m, 2, 3)
    blend = smooth(.75, .08, t)*s.c['fade']
    c += blend[..., None, None]*[1.34, .82, .59]


def curls(h, sign):
    s = h.s
    if not s.female:
        return
    r = seed(h, sign, 713)
    n, m = (11, 25) if h.full else (6, 14)
    t = np.linspace(.0, 1., m)[None, :]
    phase = r.uniform(-.84, .91, (n, 1))
    offset = r.uniform(-.11, .12, (n, 1))
    a = 1.124+offset+.153*t+.067*t*np.sin(8.26*t+phase+sign)
    length = r.uniform(.62, 1.31, phase.shape)*s.c['strand_mm']
    i = 1.195+t*(.31+length/85.)
    d = normal(sign*a, i)
    depth = s.c['arc_mm']*np.sin(.83*P*t)+.71*np.sin(11.*t+phase)-.86
    p = s.surface(d, depth)
    p[:, :, 0] += sign*t*(2.1+1.75*np.sin(7.3*t+phase))
    width = r.uniform(.113, .189, phase.shape)*(.05+1.-t**1.48)
    h.ribbon(p, d, width, .09*width, r.uniform(.9, 1.88, phase.shape), 'tendrils_wisp', 2)


def groom(p, k, config, level):
    h = Layers(Scalp(p, k, config), level)
    h.lining()
    for sign in (-1., 1.):
        flanks(h, sign)
        mantle(h, sign)
        brow(h, sign)
        follicles(h, sign)
        temples(h, sign)
        fringe(h, sign)
        curls(h, sign)
    part_index = len(h.parts)
    divide(h)
    # A warmer reveal in the root shadow between opposing flows.
    h.parts[part_index][3][:] *= 1.63
    crown(h)
    lower_knot(h)
    for q, f, n, colour, _ in h.parts:
        # Transport can reverse very short split cells at a fold.
        a, b, c = q[f].transpose(1, 0, 2)
        reverse = (np.cross(b-a, c-a)*n[f].sum(1)).sum(1) < 0.
        f[reverse] = f[reverse, ::-1]
        np.clip(colour, .0, 1., out=colour)
    return h


def fiber(blob, k, config=None):
    """Modulate the V15.4 hair field with correlated root pigmentation and AO."""
    cfg = read_json(SPEC)[k] if config is None else config
    check(cfg)
    doc, buf = parse(blob)
    require(doc['nodes'][0]['name'] == k, 'Unexpected owner')
    x, y, r, b = TILE
    alb = read_texture(doc, buf, 2)
    orm = read_texture(doc, buf, 0)
    core = alb[y:b, x:r, :3]
    opt = orm[y//2:b//2, x//2:r//2]
    require(np.mean(opt[:, :, 2] == 255) > .91 and (opt[:, :, 3] == 0).all(), 'Unknown atlas')
    base = core[:, :, 0].astype(float)
    lock = gaussian_filter(base, (21., 2.5), mode='wrap')
    value = 98.+1.31*(base-157.)+1.05*(lock-157.)
    core[:] = np.rint(value[..., None]*[1., .964, .949]).clip(44., 202.)
    band = value.reshape(opt.shape[0], 2, opt.shape[1], 2).mean((1, 3))
    opt[:, :, 0] = np.rint(94.+1.13*(band-98.)).clip(52., 208.)
    opt[:, :, 1] = np.rint(248.-cfg['sheen']*(32.+.43*(band-108.))).clip(183., 250.)
    core[:30, :26] = 226
    opt[:15, :13] = [202, 236, 0, 0]
    buf = texture(doc, buf, 2, alb)
    return repack(doc, texture(doc, buf, 0, orm), {})


def bake(blob: bytes, k: str, config=None, *, level='full', material='matched'):
    """Append only typed hair streams and the reserved V11 fibre chart."""
    require(k in ('f1', 'm1') and level in ('full', 'medium'), 'Invalid hair style')
    cfg = read_json(SPEC)[k] if config is None else config
    check(cfg)
    require(material in ('fiber', 'matched'), 'Unknown fibre mode')
    doc, buf = parse(blob)
    mesh, = doc['meshes']
    prim, = mesh['primitives']
    require(doc['nodes'][0]['name'] == k and len(prim['targets']) == 13, 'Expected registered V15.4 head')
    attr = prim['attributes']
    require(set(attr) == {'POSITION', 'NORMAL', 'COLOR_0', 'TEXCOORD_0', 'JOINTS_0', 'WEIGHTS_0'},
            'Unknown vertex layout')
    def read(idx):
        return channel(doc, buf, idx)
    origin = np.array(CENTRES[k])*1000.
    points = read(attr['POSITION']).astype(float)*1000. - origin
    require(np.all(read(attr['JOINTS_0']) == [0, 1, 0, 0]), 'Unknown neck rig')
    faces = read(prim['indices']).reshape(-1, 3)
    h = groom(points, k, cfg, level)
    q, f, n, color, uv = h.finish()
    streams = {}
    def append(idx, values):
        old = read(idx)
        streams[idx] = np.vstack([old, values.astype(old.dtype)])
    append(attr['POSITION'], (q+origin)*.001)
    append(attr['NORMAL'], n)
    append(attr['COLOR_0'], color)
    append(attr['TEXCOORD_0'], uv)
    append(attr['JOINTS_0'], np.tile([0, 1, 0, 0], (len(q), 1)))
    append(attr['WEIGHTS_0'], np.tile([0., 1., 0., 0.], (len(q), 1)))
    streams[prim['indices']] = np.vstack([faces, f+len(points)]).reshape(-1, 1).astype('<u4')
    for target in prim['targets']:
        for i in target.values():
            append(i, np.zeros((len(q), read(i).shape[1]), dtype='<f4'))
    buf = tile(doc, buf, read(attr['TEXCOORD_0']), faces)
    doc['asset']['copyright'] += ' AGE procedural groom V15.5.'
    stats = dict(version='15.5', material=material, level=level, config=cfg, vertices=len(q), triangles=len(f),
                 groups=h.counts, max_y_mm=float(q[:, 1].max()), min_y_mm=float(q[:, 1].min()))
    out = previous_fiber(repack(doc, buf, streams), k)
    if material == 'fiber':
        out = fiber(out, k, cfg)
    return out, stats

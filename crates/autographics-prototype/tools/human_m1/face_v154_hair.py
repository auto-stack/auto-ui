"""Layered swept groom with stable hair roots on the V15.3 shared scalp.

All paths and widths are head-local mm. In matched mode the texture atlas is
identical to V15.3. Fiber mode changes only reserved hair swatches.
"""
from pathlib import Path
import numpy as np
from scipy.ndimage import gaussian_filter1d, gaussian_filter, map_coordinates

from face_v10_hair import TILE
from face_v11_hair import tile, chart, quads, unit, normal, P
from face_v11_skin import read_texture, texture
from face_v12_hair import seed, knot, crown, flanks
from face_v153_hair import (Scalp as BaseScalp, Layers as BaseLayers, mantle, brow,
                            follicles, check as prior_check)
from mv_measure import read_json
from nose_v5_mesh import parse, channel, repack
from nose_views import CENTRES
from surface import smooth
from verify import require

SPEC = Path(__file__).with_suffix('.at')
EXTRA = dict(spread_mm=(.5, 3.), waver_mm=(.25, 2.7), taper_mm=(9., 33.),
             arc_mm=(1., 6.), sheen=(.0, 1.))


def check(cfg):
    require(isinstance(cfg, dict) and set(EXTRA) <= cfg.keys(), 'Missing V15.4 guide controls')
    prior_check({key: value for key, value in cfg.items() if key not in EXTRA})
    for k, (a, b) in EXTRA.items():
        require(type(cfg[k]) in (float, int) and a <= cfg[k] <= b, 'Invalid guide '+k)


class Scalp(BaseScalp):
    def divide(self, u):
        d = super().divide(u)
        d[..., 0] += .032*np.sin(4.7*u-.29) - .011*np.sin(16.*u+.5) - .005*np.sin(61.*u)
        return unit(d)

    def hairline(self, a):
        # Soften the frontal cusp without smoothing away the temporal corner.
        root = super().hairline(a)
        front = smooth(1.23, .75, abs(a))
        return root + front*(.014*np.cos(5.3*a+.64) - .012*np.cos(13.*a-.8))

    def depth(self, d):
        a = abs(np.arctan2(d[..., 0], d[..., 2]))
        y = d[..., 1]
        temple = smooth(.95, 1.27, a)*smooth(2.65, 1.99, a)*smooth(.93, .53, y)
        return super().depth(d)-1.5*temple


def softened(x, s=.68):
    return gaussian_filter1d(x, s, axis=1, mode='nearest')


class Layers(BaseLayers):
    def part(self, p, f, n, dye, uv, name):
        s = self.s
        d = unit(p-s.center)
        a = np.arctan2(d[:, 0], d[:, 2])
        m = s.margin(d)
        if name in ('comb', 'temple', 'crown'):
            # Ease the panel under the trailing fibres instead of exposing
            # an entire row where two guiding directions meet.
            edge = smooth(19., -1., m)
            side = smooth(.98, 1.36, abs(a))*smooth(2.9, 2.24, abs(a))*smooth(57., 11., m)
            p = p - d*(edge*1.45 + side*1.88)[:, None]
            n = unit(.83*n+.17*d)
            dye = .81*dye
        if name in ('temple_locks', 'temple_filaments', 'temple_veil'):
            p = p - d*(1.95*smooth(26., 0., m))[:, None]
        if name == 'scalp':
            # The close-cut male lining must back the fibres over the
            # mastoid even where a local scalp estimate turns inward.
            zone = smooth(1.34, 1.78, abs(a))*smooth(2.66, 2.21, abs(a))
            zone *= smooth(-2., 6., m)*smooth(34., 13., m)
            raise_mm = (3.8 if s.female else 5.1)*zone
            raise_mm += 1.28*smooth(.35, .73, abs(a))*smooth(1.28, 1.04, abs(a))*smooth(23., 9., m)
            p = p + d*raise_mm[:, None]
        super().part(p, f, n, dye, uv, name)

    def ribbon(self, tracks, guides, width, relief, dye, name, cols=3):
        # Use local, deterministic variation. Strip order cannot change
        # another group or either side of the part.
        count, length = tracks.shape[:2]
        t = np.linspace(0., 1., length)[None, :]
        wave = np.sin(P*t)
        if name in ('locks', 'filaments', 'temple_locks', 'temple_filaments',
                    'forelock', 'strays', 'wisps', 'anchor', 'parting', 'coil'):
            key = sum((j+1)*ord(c) for j, c in enumerate(name))
            rng = np.random.default_rng([self.s.c['seed'], key, int(tracks[..., 0].mean() > 0.)])
            phase = rng.uniform(-P, P, (count, 1))
            tangent = unit(np.gradient(tracks, axis=1))
            across = unit(np.cross(tangent, guides))
            div = self.s.c['waver_mm']*(.58 if name in ('locks', 'filaments', 'coil') else .31)
            bend = div*wave*(np.sin(12.3*t+phase)+.34*np.sin(21.6*t+phase*.47))
            drift = wave*(.49*np.cos(11.*t-phase)+.19*np.sin(28.*t+phase))
            tracks = softened(tracks+across*bend[..., None]+guides*drift[..., None])
            if name in ('forelock', 'wisps', 'strays'):
                tracks -= guides*(1.79*(1.-t)**3+.36*t)[..., None]
            width = width*(.86+.11*np.sin(9.*t+phase))
            relief = relief*.91
        if name == 'follicles':
            # Shortened, staggered roots melt into the hairline before they
            # can become an isolated dark fragment.
            tracks = tracks.copy()
            tracks[:, :, 1] += 1.04*(1.-t)**2
        if cols == 2 and name != 'follicles':
            width = np.sqrt(width**2+.089**2)*smooth(.0, .085, width)+.011
        super().ribbon(tracks, guides, width, relief, dye, name, cols)
        q, _, normals, pigment, uv = self.parts[-1]
        # Frame outliers at turning points give broad plastic glints. Keep
        # periodic microstructure but transport across neighbouring samples.
        if name not in ('part', 'scalp'):
            shape = count, length, cols, 3
            rays = guides[:, :, None, :]
            fitted = softened(normals.reshape(shape), .76)
            normals[:] = unit(.79*fitted+.21*rays).reshape(-1, 3)
        if name in ('follicles', 'fuzz', 'wisps', 'taper', 'tendrils', 'temple_veil', 'strays'):
            ray = unit(q-self.s.center)
            band = smooth(72., 26., q[:, 1])*smooth(55., 71., abs(q[:, 0]))
            fade = band*(.31 if name in ('taper', 'temple_veil') else .18)
            if name == 'follicles':
                fade += .25*smooth(5., -1.3, self.s.margin(ray))
            pigment[:] = np.clip(pigment+fade[:, None]*[.61, .39, .27], .0, 1.)
        if name == 'filaments':
            self.veins(tracks, guides)

    def veins(self, tracks, guides):
        # A second generation of fine children follows selected locks.
        # Maximum separation near mid-arc, rejoin well inside the parent.
        if not self.full:
            return
        count, length = tracks.shape[:2]
        rng = np.random.default_rng([self.s.c['seed'], 1231, int(tracks[:, :, 0].mean() > 0)])
        t = np.linspace(0., 1., length)[None, :]
        side = unit(np.cross(np.gradient(tracks, axis=1), guides))
        phi = rng.uniform(-P, P, (count, 1))
        span = self.s.c['spread_mm']*np.sin(P*t)**.94
        shift = span*(np.sin(8.*t+phi)+.42*np.cos(17.*t+1.3*phi))
        lift = .65*np.sin(P*t)**.66-.32+.37*np.sin(12.*t-phi)
        p = tracks+side*shift[..., None]+guides*lift[..., None]
        w = rng.uniform(.088, .145, (count, 1))*(.07+np.sin(P*t)**.65)
        self.ribbon(p, guides, w, 0., rng.uniform(.58, 1.43, (count, 1)), 'children', 2)


def divide(h):
    """Broad recessed root strip with naturally staggered dark crossovers."""
    s = h.s
    count = 71 if h.full else 41
    u = np.linspace(.0, .74, count)
    d = s.divide(u)
    lift = -1.14+.47*smooth(.01, .13, u)-.7*smooth(.5, .72, u)
    tracks = s.surface(d, lift)
    width = .23+1.03*np.sqrt(np.maximum(0., np.sin(P*u/.74)))*(1.+.16*np.sin(46.*u+.54))
    h.ribbon(tracks[None], d[None], width[None], 0., 1., 'part', 5)
    c = h.parts[-1][3].reshape(count, 5, 3)
    c[:, 1:4] = [.084, .059, .038]
    c[:, 2] = [.147, .088, .061]
    for sign in (-1., 1.):
        r = seed(h, sign, 191)
        count = 108 if h.full else 50
        t = np.linspace(.0, 1., 12 if h.full else 9)[None, :]
        u = (np.arange(count)[:, None]+r.uniform(.0, 1., (count, 1)))/count*.77
        rays = s.divide(u+.064*t)
        rays[:, :, 0] += sign*(-.019+.23*t+.014*np.sin(133.*u+sign*1.4))
        rays = unit(rays)
        lift = r.uniform(.75, 1.63, (count, 1))*np.sin(P*t)-1.64*(1.-t)**2-1.8*t**3
        p = s.surface(rays, lift)
        w = r.uniform(.098, .188, (count, 1))*(.06+np.sin(t*P)**.8)
        h.ribbon(p, rays, w, 0., r.uniform(.9, 1.32, (count, 1)), 'parting', 2)

def temples(h, sign):
    """Tapered side locks, grown from a shared veil in front of the pinna."""
    s = h.s
    r = seed(h, sign, 180)
    n, m = (46, 19) if h.full else (27, 12)
    t = np.linspace(0., 1., m)[None, :]
    u = np.linspace(0., 1., n)[:, None]
    # Fill the interior of the sideburn before adding individual wisps.
    width = .094 if s.female else .121
    a = 1.263+(2.*u-1.)*width*(1.-.49*t**1.61)
    a += .071*(1.-t)-.078*np.sin(P*t)**1.24+.028*t+.009*np.sin(11.*u+7.*t)
    tip = 1.563+s.c['taper_mm']/78.*(.34+.65*np.sin(P*u)**.79)+.029*np.cos(22.*u)
    inclination = (1.135+.056*u)*(1.-t)+t*tip
    axis = normal(sign*a, inclination)
    w = np.sin(P*u)**.57
    height = (.59+.8*w)*np.sin(t*P)**.81-.28-1.56*(1.-w)-1.34*smooth(.85, 1., t)
    q = s.surface(axis, height)
    coords = chart(.12+.72*u, .18+.66*t)
    pigment = (.63+.48*w+.18*np.sin(71.*u))*(.73+1.45*t)
    h.part(q.reshape(-1, 3), quads(np.arange(n*m).reshape(n, m)), axis.reshape(-1, 3),
           pigment, coords.reshape(-1, 2), 'temple_base')
    shade = h.parts[-1][3].reshape(n, m, 3)
    shade += (.82*smooth(.56, 1., t)+.33*(1.-w))[..., None]*[.34, .172, .115]
    pick = r.integers(0, n, 68 if h.full else 30)
    shape = len(pick), 1
    line = q[pick]+axis[pick]*(r.uniform(.36, 1.26, shape)*np.sin(.91*P*t))[..., None]
    line[:, :, 1] += t*r.uniform(-3., 2.3, shape)
    line[:, :, 2] += t*r.uniform(-1.64, 1.66, shape)
    sizes = r.uniform(.14, .23, shape)*(.07+np.sin(.97*P*t)**.72)
    h.ribbon(line, axis[pick], sizes, .05*sizes, r.uniform(.7, 1.43, shape), 'taper', 2)
    # Comb over the ear along the rim, instead of clipping vertical blades
    # obliquely against the cheek.
    n = 107 if h.full else 51
    u = (np.arange(n)[:, None]+r.random((n, 1)))/n
    end = 1.38+1.52*u
    angle = end-(1.-t)*r.uniform(.27, .49, (n, 1))
    tilt = s.hairline(sign*end)-r.uniform(.095, .274, (n, 1))-(1.-t)*r.uniform(.26, .52, (n, 1))
    axis = normal(sign*angle, tilt)
    b = np.sin(t*P)
    height = (1.92+.62*np.sin(26.*u))*b**.87-3.11*(1.-b)
    q = s.surface(axis, height)
    width = r.uniform(.24, .59, (n, 1))*(.09+b)
    h.ribbon(q, axis, width, .14*width, r.uniform(.72, 1.23, (n, 1)), 'temple_veil')
    if not s.female:
        return
    # Two fitted, soft, asymmetrical loose curls with staggered ends.
    m = 9 if h.full else 5
    t = np.linspace(0., 1., 24 if h.full else 14)[None, :]
    cluster = np.repeat([0., 1.], m)[:, None]
    phi = r.uniform(-.19, .18, (2*m, 1))
    a = .889+.073*cluster+.265*t+.057*t*np.sin(2.25*P*t+.27*sign+phi)+phi*.087
    length = s.c['strand_mm']*(.97-.25*cluster+.09*sign)+r.uniform(-4.1, 4.24, phi.shape)
    i = 1.095+t*(.458+length/81.)
    rays = normal(sign*a, i)
    rise = s.c['arc_mm']*np.sin(.79*P*t)+.38*np.sin(13.*t+phi)-.53
    line = s.surface(rays, rise)
    line[:, :, 0] += sign*2.11*t**2
    line[:, :, 2] -= cluster*2.07*t
    width = r.uniform(.13, .22, phi.shape)*(.05+1.-t**1.52)
    h.ribbon(line, rays, width, .07*width, r.uniform(.93, 1.46, phi.shape), 'tendrils', 2)


def lower_knot(h):
    size = h.s.c['bun_mm']
    if not size:
        return
    s = h.s
    start = len(h.parts)
    knot(h)
    old = unit(np.array([.09, .63, -.82]))
    new = unit(np.array([.09, -.125, -.996]))
    src = s.center+old*(s.radius(old[None])[0]+size*.49)
    dst = s.center+new*(s.radius(new[None])[0]+size*.28)
    rotation = np.arctan2(new[1], -new[2])-np.arctan2(old[1], -old[2])
    a, b = np.cos(rotation), np.sin(rotation)
    rot = np.array([[1., 0., 0.], [0., a, b], [0., -b, a]])
    for p, _, n, _, _ in h.parts[start:]:
        p[:] = (p-src)@rot+dst
        n[:] = n@rot


def groom(p, k, config, level):
    h = Layers(Scalp(p, k, config), level)
    h.lining()
    for sign in (-1., 1.):
        flanks(h, sign)
        mantle(h, sign)
        brow(h, sign)
        follicles(h, sign)
        temples(h, sign)
    divide(h)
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
    """Replace the reserved hair material, keeping iris and head texels unchanged."""
    cfg = read_json(SPEC)[k] if config is None else config
    check(cfg)
    doc, buf = parse(blob)
    require(doc['nodes'][0]['name'] == k, 'Unknown material owner')
    x, y, r, b = TILE
    alb = read_texture(doc, buf, 2)
    orm = read_texture(doc, buf, 0)
    out = orm[y//2:b//2, x//2:r//2]
    require(np.mean(out[:, :, 2] == 255) > .91 and (out[:, :, 3] == 0).all(),
            'Expected the reserved fibre tile')
    rng = np.random.default_rng([cfg['seed'], 4201])
    rows, cols = np.indices((b-y, r-x))
    def field(sx, sy):
        v = gaussian_filter(rng.standard_normal(rows.shape), (sy, sx), mode='wrap')
        return v/v.std()
    drift = .47*field(15., 75.) + .31*field(5.3, 24.)
    pigment = (.70*field(.78, 53.) + .28*field(2.03, 17.) + .31*field(.48, 18.))
    shade = map_coordinates(pigment, [rows, cols+drift], mode='wrap')
    value = 157.+37.*np.tanh(shade*.93)+12.*field(3., 66.)
    core = alb[y:b, x:r, :3]
    core[:] = np.rint(value[..., None]*[1., .965, .943]).clip(62, 240).astype('u1')
    core[:30, :25] = 166
    # Narrowing specular widths to fight aliasing would cause pinpricks.
    # Use a broader and lower-contrast lobe, correlated to long-axis pigment.
    avg = shade.reshape(out.shape[0], 2, out.shape[1], 2).mean((1, 3))
    out[:, :, 1] = np.rint(246.-cfg['sheen']*(23.+17.*np.tanh(avg))).clip(178, 248)
    out[:, :, 0] = np.rint(202.+13.*np.tanh(avg))
    out[:15, :13] = [226, 221, 0, 0]
    buf = texture(doc, buf, 2, alb)
    buf = texture(doc, buf, 0, orm)
    return repack(doc, buf, {})


def bake(blob: bytes, k: str, config=None, *, level='full', material='matched'):
    """Append only typed hair streams and the reserved V11 fibre chart."""
    require(k in ('f1', 'm1') and level in ('full', 'medium'), 'Invalid hair style')
    cfg = read_json(SPEC)[k] if config is None else config
    check(cfg)
    require(material in ('fiber', 'matched'), 'Unknown fibre mode')
    doc, buf = parse(blob)
    mesh, = doc['meshes']
    prim, = mesh['primitives']
    require(doc['nodes'][0]['name'] == k and len(prim['targets']) == 13, 'Expected registered V15.3 head')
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
    doc['asset']['copyright'] += ' AGE procedural groom V15.4.'
    stats = dict(version='15.4', material=material, level=level, config=cfg, vertices=len(q), triangles=len(f),
                 groups=h.counts, max_y_mm=float(q[:, 1].max()), min_y_mm=float(q[:, 1].min()))
    out = repack(doc, buf, streams)
    if material == 'fiber':
        out = fiber(out, k, cfg)
    return out, stats

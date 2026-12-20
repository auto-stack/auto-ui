"""V15.3 scalp-relative grooming for the two registered V15.2 adult heads.

All guides and widths are in head-local millimetres. The fibre atlas, material,
rig weights and animated facial prefix use the exact V14/V15.2 layout.
"""
from pathlib import Path
import numpy as np
from scipy.interpolate import CubicSpline
from scipy.ndimage import gaussian_filter1d

from face_v11_hair import Layers as BaseLayers, chart, check as prior_check, normal, quads, tile, unit, P
from face_v12_hair import seed, knot, crown, flanks
from face_v14_hair import Scalp as BaseScalp
from mv_measure import read_json
from nose_v5_mesh import parse, channel, repack
from nose_views import CENTRES
from surface import smooth
from verify import require

SPEC = Path(__file__).with_suffix('.at')
RANGES = dict(sweep_mm=(4., 28.), root_mm=(2., 9.), strand_mm=(10., 44.), wave_mm=(0., 4.))


def check(cfg):
    require(isinstance(cfg, dict) and set(RANGES) <= cfg.keys(), 'Incomplete guide controls')
    prior_check({k: v for k, v in cfg.items() if k not in RANGES})
    for key, (low, high) in RANGES.items():
        require(type(cfg[key]) in (float, int) and low <= cfg[key] <= high, 'Invalid guide '+key)


class Scalp(BaseScalp):
    def hairline(self, a):
        # A wider arc at the forehead. A recess above each temple makes room
        # for hair rooted independently at the temporal corners.
        w = np.abs(a)
        front = smooth(1.25, .85, w)
        recession = (.060 if self.female else .10)*np.exp(-((w-.79)/.17)**2)
        asymmetry = .018*np.sin(4.1*a+1.45)+.008*np.sin(19.*a-1.3)
        return super().hairline(a) + front*(.048+asymmetry-.69*recession)

    def depth(self, d):
        # Ease the exaggerated shoulder of a thick forelock near the scalp.
        bulk = super().depth(d)
        margin = self.margin(d)
        soften = smooth(0., 3., margin)*smooth(26., 8., margin)
        return bulk*(1.-.22*soften)

    def divide(self, u):
        # A slightly serpentine divide narrows toward the occipital field.
        start = self.hairline(self.c['part'])-.022
        angle = start - 1.59*u
        x = self.c['part']*(.72+.28*np.sin(angle))
        x += .022*np.sin(10.*u+1.17)+.013*np.sin(22.*u+.5)+.006*np.sin(61.*u)
        disk = np.sqrt(1.-x*x)
        return np.stack([x, disk*np.cos(angle), disk*np.sin(angle)], axis=-1)


class Layers(BaseLayers):
    def part(self, p, f, n, dye, uv, name):
        # Lower the lining at the ears and tuck the temple tips into the scalp.
        if name in ('scalp', 'temple', 'temple_locks', 'temple_filaments'):
            d = unit(p-self.s.center)
            a = np.abs(np.arctan2(d[:, 0], d[:, 2]))
            m = self.s.margin(d)
            rim = smooth(1.18, 1.54, a)*smooth(2.56, 1.96, a)*smooth(23., 1., m)
            p = p - d*(1.75*rim)[:, None]
            if name == 'scalp':
                uv = chart(.48 + .31*np.sin(5.4*a), .16+.56*smooth(-3., 75., m))
        super().part(p, f, n, dye, uv, name)
        # Low-contrast transitional pigment at the exposed thin ends.
        if name in ('scalp', 'follicles', 'temple', 'temple_veil', 'taper', 'strays', 'tendrils'):
            pts, _, _, pigment, _ = self.parts[-1]
            ray = unit(pts-self.s.center)
            margin = self.s.margin(ray)
            blend = smooth(8., -2., margin)*(.85 if name == 'follicles' else .65 if name == 'taper' else .15)
            pigment[:] = pigment*(1.-blend[:, None])+blend[:, None]*[.49, .29, .21]

            if name == 'scalp':
                marker = smooth(12., .0, margin) * smooth(1.4, 1.08, abs(np.arctan2(ray[:, 0], ray[:, 2])))
                pigment[:] = pigment + marker[:, None]*[.26, .157, .102]

    def ribbon(self, tracks, guides, width, relief, dye, name, cols=3):
        # Retain width at subpixel scale while tapering the contrast. The last
        # sample remains narrow enough to avoid blunt two-pixel clipped ends.
        if cols == 2:
            filtered = np.sqrt(np.square(width)+.105**2)
            dye = dye*(1.+2.45*(1.-width/filtered))
            width = .011 + filtered*.88*smooth(.0, .047, width)
        super().ribbon(tracks, guides, width, relief, dye, name, cols)
        if name in ('tendrils', 'strays', 'taper'):
            p, _, _, colour, _ = self.parts[-1]
            end = smooth(69., 18., p[:, 1])*smooth(55., 66., abs(p[:, 0]))
            colour += end[:, None]*[.34, .17, .082]


def mantle(h, sign):
    """Two connected comb fields plus a family of independently lifted wavy locks."""
    s = h.s
    c = s.c
    r = seed(h, sign, 105)
    f = s.female
    long = sign < 0.
    n, m = (107, 45) if h.full else (65, 24)
    u = np.linspace(0., 1., n)
    root = s.divide(u)
    root[:, 0] += sign*(.008+.007*np.sin(56.*u+sign)+.009*np.cos(102.*u))
    root = unit(root)
    if f:
        via = [root, unit(root+[sign*.23, .132, .091]),
               normal(sign*(.56+.32*u), 1.055-.90*u+.19*u**3),
               normal(sign*(1.01+.33*u), 1.255-1.00*u+.16*u**3),
               normal(sign*(1.37+.27*u), 1.414-1.10*u+.18*u**3),
               normal(sign*(1.95+.16*u), 1.26-.72*u+.11*u**3),
               normal(sign*(2.53+.15*u), 1.134-.46*u), normal(sign*(3.12-.02*u), 1.011-.30*u)]
        knots = [0., .102, .211, .33, .46, .61, .83, 1.]
    else:
        via = [root, unit(root+[sign*.23, .21, .127]),
               normal(sign*((.23 if long else .64)+.84*u), 1.006-.94*u+.16*u**2),
               normal(sign*((.76 if long else .94)+.86*u), 1.164-.86*u+.18*u**2),
               normal(sign*(1.24+1.48*u), 1.399-.58*u+.27*u*u),
               normal(sign*(1.51+1.55*u), 1.468+.61*smooth(.18, .87, u))]
        knots = [0., .135, .315, .516, .72, 1.]
    t = np.linspace(0., 1., m)
    d = unit(CubicSpline(knots, np.stack(via, axis=1), axis=1)(t))
    u, t = u[:, None], t[None, :]
    a = np.arctan2(d[..., 0], d[..., 2])
    angle = np.arccos(d[..., 1])
    b = np.sin(P*t)
    lobes = (np.sin(27.*u+8.2*t+sign)+.42*np.sin(14.*u-17.*t)+.19*np.cos(45.*u+3.*t))
    wave = c['wave_mm']*lobes*b**.65
    tilt = angle + wave*.011
    tilt += (.096 if f else .078)*smooth(.53, .0, u)*np.exp(-((t-.322)/.175)**2)*smooth(.0, .10, t)
    d = normal(a, tilt)
    amp = np.sin(P*t)**.68
    lift = (4.3 if f else 9.4 if long else 6.2)*np.exp(-((t-(.16 if f else .28))/.19)**2)
    ridge = smooth(.0, .097, t)*smooth(1., .73, t)
    detail = np.cos(53.*u+1.5*lobes)+.38*np.sin(135.*u+3.3*t)
    elevation = (lift*smooth(.71, .03, u)+2.8*amp+wave+.81*detail)*ridge
    elevation -= 3.7*smooth(.76, 1., u)+4.7*smooth(.79, 1., t)
    elevation -= 1.65*smooth(.08, .0, u)
    elevation -= 1.42*smooth(.07, .0, t)
    elevation -= 4.5*smooth(.12, .0, u)*smooth(.143, .064, t)
    # Bound the undercoat by the actual hairline instead of an overhanging
    # row connecting the entire brow to the temporal corner.
    margin = s.margin(d)
    elevation -= np.maximum(2.-margin, 0.)*.28
    elevation -= smooth(1.12, 1.42, abs(a))*smooth(2.45, 1.76, abs(a))*smooth(27., 0., margin)*(2.5 if f else 6.7)
    p = gaussian_filter1d(s.surface(d, elevation), .56, axis=1, mode='nearest')
    raw = unit(np.cross(np.gradient(p, axis=0), np.gradient(p, axis=1)))
    raw[(raw*d).sum(-1) < 0.] *= -1.
    normals = unit(.55*raw+.45*d)
    across = 1.-abs(np.arange(n)[:, None]%18-9)/9.
    uv = chart(.13+.76*across, .14+.74*t)
    shade = (.42+.53*ridge)*(1.+.20*detail+.12*lobes)
    h.part(p.reshape(-1, 3), quads(np.arange(n*m).reshape(n, m)),
           normals.reshape(-1, 3), shade, uv.reshape(-1, 2), 'comb')
    # Each root cluster has an independent lift, a centre ribbon and two or
    # more fine strands that separate near the crest before settling.
    count = 42 if h.full else 23
    picks = np.rint(np.linspace(2, n-3, count) + r.uniform(-1., 1., count)).astype(int)
    rays = d[picks]
    axis = unit(np.cross(np.gradient(p[picks], axis=1), rays))
    phase = r.uniform(0., 2.*P, (count, 1))
    tapered = np.sin(P*t)**.74
    sway = (r.uniform(-5., 4., (count, 1))+1.53*np.sin(3.*P*t+phase))*tapered
    rise = r.uniform(.87, 3.48, (count, 1))*tapered + .38*np.sin(2.7*P*t+phase)*tapered
    rise -= 1.88*smooth(.13, 0., t) + 2.1*smooth(.68, 1., t)
    base = p[picks] + rays*rise[..., None]+axis*sway[..., None]
    widths = r.uniform(.43, 1.29, (count, 1))*(.05+.96*tapered)
    h.ribbon(base, rays, widths, widths*.18, r.uniform(.78, 1.46, (count, 1)), 'locks')
    ids = np.tile(np.arange(count), 2 if h.full else 1)
    shape = len(ids), 1
    lift = (r.uniform(.26, 1.73, shape)+.61*np.cos(7.3*t+phase[ids]))*tapered
    spread = (r.uniform(-2.4, 2.4, shape)+.73*np.sin(11.5*t+phase[ids]))*tapered
    line = base[ids]+rays[ids]*lift[..., None]+axis[ids]*spread[..., None]
    h.ribbon(line, rays[ids], r.uniform(.07, .19, shape)*(.08+tapered), 0.,
             r.uniform(.52, 2.18, shape), 'filaments', 2)

def seam(h):
    """A recessed warm scalp strip at the base of opposing parted bundles."""
    s = h.s
    r = seed(h, 1., 112)
    u = np.linspace(.012, .756, 84 if h.full else 43)
    d = s.divide(u)
    t = u[None, :]
    line = s.surface(d, -.86+.67*smooth(.0, .14, u))
    w = np.sin(P*(u-u[0])/(u[-1]-u[0]))**.62
    width = (.025+w*(.63+.25*np.cos(22.*u)+.098*np.sin(161.*u)))[None, :]
    h.ribbon(line[None], d[None], width, .03*width, .72+.6*np.sin(P*t), 'part', 3)
    pigment = h.parts[-1][3].reshape(len(u), 3, 3)
    pigment[:, 1] = np.array([.19, .115, .077])*(.69+.25*w[:, None])
    pigment[:, (0, 2)] *= 1.72
    for sign in (-1., 1.):
        count = 84 if h.full else 42
        v = r.uniform(.0, .69, (count, 1))
        t = np.linspace(0., 1., 11 if h.full else 8)[None, :]
        roots = s.divide(v+.127*t*r.uniform(.66, 1.52, (count, 1)))
        roots[:, :, 0] += sign*(r.uniform(-.026, .018, (count, 1))+.21*t)
        rays = unit(roots)
        lift = -1.8*(1.-t)**3+np.sin(P*t)*r.uniform(.85, 2.25, (count, 1))-1.24*t
        tracks = s.surface(rays, lift)
        width = r.uniform(.058, .158, (count, 1))*(.1+np.sin(P*t)**.76)
        h.ribbon(tracks, rays, width, 0., r.uniform(.7, 1.55, (count, 1)), 'parting', 2)


def clusters(h, base, radii, widths, name, copies, seed_id, sign, spread):
    """Follow nearby centre curves with phase-shifted companion hairs."""
    r = seed(h, sign, seed_id)
    count, steps = base.shape[:2]
    t = np.linspace(0., 1., steps)[None, :]
    # A shallow round ridge across each lock turns under the light.
    h.ribbon(base, radii, widths, widths*.21, r.uniform(.63, 1.22, (count, 1)), name)
    ids = np.tile(np.arange(count), copies)
    shape = len(ids), 1
    axis = unit(np.cross(np.gradient(base, axis=1), radii))
    twist = r.uniform(-P, P, shape)
    lateral = ((r.uniform(-1., 1., shape)+.41*np.sin(2.*P*t+twist))*spread
               * (.27+.73*np.sin(.76*P*t)))
    lift = (r.uniform(.15, .62, shape)+.35*np.sin(10.*t+twist))*np.sin(.82*P*t)
    lines = base[ids]+axis[ids]*lateral[..., None]+radii[ids]*lift[..., None]
    # Stagger the tapered tips by arc length without scaling the guide at the root.
    tang = unit(np.gradient(lines, axis=1))
    lines += tang*(t**2*r.uniform(-3.4, 3.6, shape))[..., None]
    w = r.uniform(.062, .151, shape)*(.07+np.sin(P*t)**.79)
    h.ribbon(lines, radii[ids], w, 0., r.uniform(.8, 2.08, shape), 'strays', 2)


def brow(h, sign):
    """Graduated frontal wave with a few lower, loose locks."""
    s = h.s
    r = seed(h, sign, 126)
    f = s.female
    long = sign < 0
    count = 14 if h.full else 8
    t = np.linspace(0., 1., 29 if h.full else 19)[None, :]
    u = (np.arange(count)[:, None]+r.uniform(.0, 1., (count, 1)))/count
    start = np.arctan2(s.divide(.0)[0], s.divide(.0)[2])
    end = (1.19+.36*u if f else 1.10+.32*u)+r.uniform(-.07, .09, (count, 1))
    # The outer crest falls sooner on the heavier side of a male swept cut.
    az = start+sign*(end-sign*start)*(t+.056*np.sin(2.*P*t))
    falloff = 1.-smooth(.26, .97, u)
    root = s.hairline(start)-.092-.169*u
    line = 1.125+.30*smooth(.39, 1.39, abs(az))
    if long and not f:
        line -= .052*np.exp(-((az+.64)/.23)**2)
    blend = smooth(.14, .74, t)
    crest = np.sin(t*P)**.87
    phase = r.uniform(-.7, .7, (count, 1))
    swing = s.c['sweep_mm']*(.93 if f else .74 if long else .42)
    dip = (swing*falloff+1.9*np.sin(14.*u))*smooth(.12, .58, t)
    dip *= 1.-smooth(.68, 1.11, t)
    tilt = root*(1.-blend)+line*blend
    tilt += (dip-7.*crest+2.9*np.sin(3.2*P*t+phase)*crest)/88.
    tilt -= .024*smooth(.71, 1., t)
    tilt += smooth(.14, .56, t)*smooth(1., .5, t)*(.032 if f else .057 if long else .025)
    rays = normal(az, tilt)
    lifts = ((7.7 if f else 11.3)+2.4*np.sin(17.*u))*crest+1.74*np.cos(8.*t+phase)*crest
    lifts -= 2.34*smooth(.16, .0, t)+3.8*smooth(.72, 1., t)
    distance = s.radius(rays)+lifts+3.5*crest
    points = gaussian_filter1d(s.center+rays*distance[..., None], 1.72, axis=1, mode='nearest')
    points[:, :, 1] += 2.6*smooth(.23, .06, t)
    widths = r.uniform(.13, .48 if f else .72, (count, 1))*(.03+crest)
    clusters(h, points, rays, widths, 'forelock', 5 if h.full else 3, 127, sign, 2.6)
    # Separate short crescents drift across the lower edge before nesting
    # back in the longer clumps. Their front ends have no shared cut line.
    r = seed(h, sign, 129)
    count = 61 if h.full else 21
    t = np.linspace(0., 1., 16 if h.full else 10)[None, :]
    low = r.uniform(.01, .55, (count, 1))
    along = low + t*r.uniform(.22, .46, (count, 1))
    curve = CubicSpline(np.linspace(0., 1., points.shape[1]), points[:3].mean(0))
    path = curve(along)
    rays = unit(path-s.center)
    bump = np.sin(t*P)
    path[:, :, 1] -= r.uniform(.94, 6.7, (count, 1))*bump**1.43
    path[:, :, 1] += r.uniform(.6, 3.5, (count, 1))*(1.-bump)
    path[:, :, 2] += r.uniform(-2.4, 2.3, (count, 1))*bump
    path += rays*(r.uniform(.4, 1.8, (count, 1))*bump-1.3*(1.-bump))[..., None]
    widths = r.uniform(.06, .169, (count, 1))*(.06+bump**.70)
    h.ribbon(path, rays, widths, 0., r.uniform(.98, 1.91, (count, 1)), 'wisps', 2)
    if not f and long:
        # Anchor the low sliding locks into the heavier field on the long side.
        t = np.linspace(0., 1., points.shape[1])[None, :]
        q = np.linspace(.0, 1., 18 if h.full else 9)[:, None]
        tracks = np.broadcast_to(points[:4].mean(0), (*np.broadcast_shapes(t.shape, q.shape), 3)).copy()
        tracks[:, :, 1] += (12.*q + .61*np.sin(17.*t+13.*q))*np.sin(P*t)**.65
        axis = unit(tracks-s.center)
        tracks -= axis*(.8 + 2.4*q)[..., None]
        widths = (.54+.16*np.cos(11.*q))*(.06+np.sin(P*t)**.8)
        h.ribbon(tracks, axis, widths, .14*widths, .84+.16*np.sin(q*23.), 'anchor')



def follicles(h, sign):
    """Short root tips biased backward, not horizontal parallel arcs over the brow."""
    s = h.s
    r = seed(h, sign, 152)
    m = 427 if h.full else 193
    t = np.linspace(0., 1., 11 if h.full else 8)[None, :]
    group = (np.arange(m)[:, None]+r.uniform(.0, 1., (m, 1)))/m
    root = sign*group*1.38
    direction = np.tanh((root-s.c['part'])*12.)
    bend = np.sin(t*P)
    a = root+direction*(r.uniform(.11, .26, (m, 1))*t+.035*bend)
    tip = r.uniform(-.91, .27, (m, 1))*s.c['root_mm']+.73*np.sin(34.*root)+.35*np.cos(61.*root)
    tilt = s.hairline(root)+tip/90.-t*r.uniform(.115, .241, (m, 1))+.015*np.sin(20.*root)*bend
    d = normal(a, tilt)
    lift = r.uniform(1.61, 4.12, (m, 1))*bend**.97-1.42*(1.-t)-.83*t
    q = s.surface(d, lift)
    q[:, :, 1] += smooth(.4, .0, t)*r.uniform(2.05, 4.51, (m, 1))
    w = r.uniform(.087, .169, (m, 1))*(.05+bend**.82)
    h.ribbon(q, d, w, 0., r.uniform(1.17, 2.96, (m, 1)), 'follicles', 2)


def temples(h, sign):
    """Soft tapered hem around the pinna and a narrow, length-graded sideburn."""
    s = h.s
    f = s.female
    r = seed(h, sign, 165)
    m = 198 if h.full else 84
    t = np.linspace(0., 1., 14 if h.full else 8)[None, :]
    u = (np.arange(m)[:, None]+r.uniform(.0, 1., (m, 1)))/m
    # Longitudinal guides join the comb over the ear.
    a0 = 1.08+1.87*u
    delta = r.uniform(.21, .49, (m, 1))
    a = a0-delta*(1.-t)
    i = s.hairline(sign*a0)-r.uniform(.039, .19, (m, 1))-(1.-t)*r.uniform(.22, .71, (m, 1))
    axis = normal(sign*a, i)
    rise = r.uniform(.87, 2.57, (m, 1))*np.sin(t*P)**.72-2.2*(1.-t)**3-1.4*t**3
    q = s.surface(axis, rise)
    width = r.uniform(.14, .49, (m, 1))*(.038+np.sin(t*P)**.72)
    h.ribbon(q, axis, width, .11*width, r.uniform(.55, 1.71, (m, 1)), 'temple_veil')
    m = 119 if h.full else 61
    t = np.linspace(0., 1., 16 if h.full else 9)[None, :]
    u = (np.arange(m)[:, None]+r.uniform(.0, 1., (m, 1)))/m
    a = 1.132+.245*u+.09*(1.-t)
    a += .011*np.sin(1.33*P*t) + (.031 if f else .049)*t
    a += r.uniform(-.031, .029, (m, 1))*np.sin(P*t)+r.uniform(-.054, .045, (m, 1))*t
    lower = 1.582+(.20 if f else .306)*(1.-(2.*u-1.)**2)+r.uniform(-.067, .081, (m, 1))
    d = normal(sign*a, 1.26*(1.-t)+lower*t)
    lift = r.uniform(.29, 1.7, (m, 1))*np.sin(P*t)**.78-1.89*(1.-t)**3+.19
    points = s.surface(d, lift)
    w = r.uniform(.097, .215 if f else .33, (m, 1))*(.035+1.-t**1.53)
    h.ribbon(points, d, w, 0., r.uniform(.71, 1.7, (m, 1)), 'taper', 2)


def tendrils(h, sign):
    """Free tapered bundles following the temporal hollows."""
    s = h.s
    f = s.female
    r = seed(h, sign, 172)
    m = 5 if h.full else 4
    t = np.linspace(0., 1., 27 if h.full else 16)[None, :]
    u = (np.arange(m)[:, None]+r.uniform(.0, 1., (m, 1)))/m
    start = .91+.21*u if f else 1.14+.12*u
    end = .97+.267*u if f else 1.17+.17*u
    a = start*(1.-t) + end*t + (.065 if f else .012)*np.sin(2.1*P*t+.83)*t
    a += .011*np.sin(21.*u)*np.sin(P*t)
    lower = 1.51+(s.c['strand_mm']*(.71+.44*u)+r.uniform(-8., 5., (m, 1)))/78.
    i = (1.115+.023*np.cos(12.*u))*(1.-t)+lower*t
    d = normal(sign*a, i)
    lift = np.sin(t*P)*r.uniform(2.87, 4.39, (m, 1))+.86*t-1.1*(1.-t)**2
    p = s.surface(d, lift)
    if f:
        # A tendril must not turn inwards with the jaw at its tip.
        p[:, :, 0] += sign*(3.4*t**2+.98*np.sin(7.*t)*t)
        p[:, :, 2] += 2.6*t**2
    width = r.uniform(.102, .215, (m, 1))*(.018+1.-t**1.17)
    clusters(h, p, d, width, 'tendrils', 2 if h.full else 1, 173, sign, .91)


def groom(p, k, config, level):
    h = Layers(Scalp(p, k, config), level)
    h.lining()
    for sign in (-1., 1.):
        flanks(h, sign)
        mantle(h, sign)
        brow(h, sign)
        follicles(h, sign)
        temples(h, sign)
        tendrils(h, sign)
    seam(h)
    crown(h)
    knot(h)
    return h

def bake(blob: bytes, k: str, config=None, *, level='full'):
    """Append only typed hair streams and the reserved V11 fibre chart."""
    require(k in ('f1', 'm1') and level in ('full', 'medium'), 'Invalid hair style')
    cfg = read_json(SPEC)[k] if config is None else config
    check(cfg)
    doc, buf = parse(blob)
    mesh, = doc['meshes']
    prim, = mesh['primitives']
    require(doc['nodes'][0]['name'] == k and len(prim['targets']) == 13, 'Expected registered V15.2 head')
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
    doc['asset']['copyright'] += ' AGE procedural groom V15.3.'
    stats = dict(version='15.3', level=level, config=cfg, vertices=len(q), triangles=len(f),
                 groups=h.counts, max_y_mm=float(q[:, 1].max()), min_y_mm=float(q[:, 1].min()))
    return repack(doc, buf, streams), stats

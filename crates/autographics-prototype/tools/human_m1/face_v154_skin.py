"""Object-attached pigment and roughness fields on the AGE dermis chart."""
from pathlib import Path

import numpy as np
from scipy.ndimage import gaussian_filter as blur

from face_v6_model import surface_component
from face_v11_skin import local_chart, noise, read_texture, texture, X0, Y0, W, H
from face_v12_projection import mesh, ROWS
from mv_measure import read_json
from nose_v5_mesh import parse, channel, repack
from surface import smooth
from verify import require

SPEC = Path(__file__).with_suffix('.at')


def check(cfg):
    names = {'capillary', 'melanin', 'film', 'follicles'}
    require(set(cfg) == names | {'seed'} and type(cfg['seed']) is int and 0 <= cfg['seed'] < 2**32
            and all(type(cfg[n]) in (int, float) and 0 <= cfg[n] <= 1.2 for n in names),
            'Invalid skin recipe')


def fields(p, valid, anchors, cfg):
    check(cfg)
    rng = np.random.default_rng(cfg['seed'])
    x, y, z = p.transpose(2, 0, 1)
    a = abs(x)
    ex, ey, ax, ay, lip = anchors
    def patch(cx, cy, w, h):
        return np.exp(-((a-cx)/w)**2 - ((y-cy)/h)**2)
    cheek = patch(38., ey-29., 21., 16.)
    bridge = patch(0., ay+16., 10., 25.)
    ala = patch(ax-4., ay+4., 9., 8.)
    eye = patch(ex-2., ey-9., 17., 5.3)
    brow = patch(ex-1., ey+12., 19., 7.)
    forehead = patch(8., ey+34., 34., 17.)
    perioral = patch(13., lip+10., 18., 7.)
    envelope = valid*smooth(-58., -34., z)*smooth(72., 52., a)*smooth(-81., -60., y)*smooth(113., 81., y)
    envelope *= 1.-smooth(20., 13., abs(a-ex))*smooth(8., 4.7, abs(y-ey))
    envelope *= 1.-smooth(30., 22., a)*smooth(12., 7., abs(y-lip))
    envelope *= 1.-smooth(ax+3., ax-4., a)*smooth(0., -5., y-ay)
    # Pigment is sampled once in chart space. Keep low frequencies chromatic.
    fine = noise(rng, a.shape, .46)
    medium = noise(rng, a.shape, 1.65)
    broad = noise(rng, a.shape, 6.)
    cloud = noise(rng, a.shape, 16.)
    spots = blur((rng.random(a.shape) < .003)*rng.uniform(.25, 1., a.shape), .96)
    hair = blur((rng.random(a.shape) < .114)*rng.random(a.shape), (.61, .44))
    jaw = np.maximum(smooth(lip+11., lip-21., y-a*.22), .83*perioral)
    follicle = cfg['follicles']*jaw*(.058 + 1.04*hair)
    perfusion = cfg['capillary']*(.038*cloud+.043*broad+.024*medium+.128*eye+.089*ala+.035*cheek)
    mottle = cfg['melanin']*(.21+.72*cheek+.31*forehead+.41*bridge)*np.minimum(2.3*spots, .27)
    grain = (.087*fine+.049*medium+.018*broad)*(.55+.44*cheek+.27*bridge+.21*forehead)
    pigment = (.66*grain[..., None]*[.82, 1., 1.07] + perfusion[..., None]*[.16, -.60, -.56]
               - mottle[..., None]*[.65, .95, 1.12] - follicle[..., None]*[1.09, 1., .87]
               - (eye*.059+perioral*.036+brow*.038)[..., None])
    # V2 cornea, inner lip and AO are outside the editable material bands.
    oil = np.clip(.94*bridge+.75*forehead+.26*cheek+.42*ala, 0., 1.)
    rough = cfg['film']*(-.105*oil+.039*medium+.034*broad-.014*eye+.02*jaw)
    return envelope, pigment, rough


def bake(blob, k, config=None):
    require(k in ('f1', 'm1'), 'Unknown actor')
    cfg = read_json(SPEC)[k] if config is None else config
    doc, buf = parse(blob)
    require(doc['nodes'][0]['name'] == k and doc['materials'][0]['extras']['age_dermis_v1'],
            'Unregistered dermis')
    attr = doc['meshes'][0]['primitives'][0]['attributes']
    p, f = mesh(blob, k)
    skin = surface_component(p, f, 520)[0]
    uv = channel(doc, buf, attr['TEXCOORD_0']).astype(float)
    eye = (p[ROWS['outer_r']]+p[ROWS['inner_r']])*.5
    anchors = (*eye[:2], *p[ROWS['ala_r'], :2], p[ROWS['seam'], 1])
    mask, pigment, rough = fields(*local_chart(p, skin, uv), anchors, cfg)
    alb, orm = (read_texture(doc, buf, i) for i in (2, 0))
    layer = alb[Y0:Y0+H, X0:X0+W, :3]
    before = layer.copy()
    layer[:] = np.rint(before*np.clip(1.+mask[..., None]*pigment, .57, 1.28)**(1./2.2)).clip(0, 255)
    slot = orm[Y0//2:(Y0+H)//2, X0//2:(X0+W)//2]
    yy, xx = np.indices(slot.shape[:2])
    protect = ((xx+X0//2 >= 913) & (xx+X0//2 <= 953) &
               (yy+Y0//2 >= 493) & (yy+Y0//2 <= 565)) | (slot[..., 3] == 0)
    offset = (mask*rough).reshape(H//2, 2, W//2, 2).mean((1, 3))
    original = slot[..., 1].copy()
    active = (~protect) & (abs(offset) > 1.e-8)
    slot[..., 1][active] = np.rint(original[active]+255.*offset[active]).clip(98, 244)
    require(np.array_equal(original[protect], slot[..., 1][protect]), 'Contact response drift')
    buf = texture(doc, buf, 2, alb)
    buf = texture(doc, buf, 0, orm)
    # Taper the apparent density of the existing six-vertex brow fibres at
    # both ends. Their lengths, attachment and animated directions stay fixed.
    ids = np.flatnonzero((abs(uv-[.978, .125]) < .00005).all(1))
    require(len(ids) == (3000 if k == 'f1' else 3660), 'Unexpected eyebrow island')
    colour = channel(doc, buf, attr['COLOR_0']).copy()
    u = abs(p[ids, 0])
    attenuation = .22*smooth(23., 12., u) + .71*smooth(40., 58., u)
    attenuation += np.tile(np.repeat([.025, .0, .13], 2), len(ids)//6)
    if k == 'm1':
        attenuation *= .65
    target = np.array([.38, .21, .16] if k == 'f1' else [.28, .15, .105])
    colour[ids] += (target-colour[ids])*attenuation[:, None]
    return repack(doc, buf, {attr['COLOR_0']: colour}), dict(
        brow_fibres=len(ids)//6, albedo_changed=int(np.any(layer != before, 2).sum()),
        roughness_changed=int((slot[..., 1] != original).sum()), recipe=cfg)

"""V15.4 spatial optics for V15.3 registered AGE heads.

Retain the exact eye optics V2 dispatch and chart. All authored values are
material parameters in the moving eye's frame. No emissive color, light
direction, reflected image or iris center is stored in this patch.
"""
from pathlib import Path

import numpy as np

from face_v11_skin import read_texture, texture
from face_v152_eye import CONFIG as OLD, CHART, LAYOUT, SIZE, check_chart, encode
from mv_measure import read_json
from nose_v5_mesh import parse, channel, repack
from surface import smooth
from verify import require


CONFIG = Path(__file__).with_suffix('.at')
BOX = (5, 10, 77, 82)
LIMITS = dict(iris_gain=(1., 3.25), iris_variation=(0., .25),
              tear_roughness=(.125, .18), edge_roughness=(.145, .23),
              sclera_gain=(1., 2.5), limbus_gain=(1., 1.7), shadow_relief=(0., 1.))


def check(cfg):
    require(isinstance(cfg, dict) and set(cfg) == {'seed', *LIMITS}, 'Invalid eye controls')
    require(type(cfg['seed']) is int and 0 <= cfg['seed'] < 2**32, 'Invalid iris seed')
    for key, (lo, hi) in LIMITS.items():
        value = cfg[key]
        require(type(value) in (int, float) and lo <= value <= hi, 'Invalid '+key)
    require(cfg['edge_roughness'] >= cfg['tear_roughness']
            and cfg['sclera_gain'] >= cfg['limbus_gain'], 'Reversed corneal profile')


def optical_tile(cfg):
    """Area-sample a 72² tile. The V2 shader maps 1 UV unit to 500 millimetres."""
    check(cfg)
    left, top, right, bottom = BOX
    ss = 4
    y, x = np.mgrid[top*ss:bottom*ss, left*ss:right*ss]
    x = ((x+.5)/(SIZE*ss) - CHART[0])*500.
    y = ((y+.5)/(SIZE*ss) - CHART[1])*500.
    r = np.hypot(x, y)
    theta = np.arctan2(y, x)
    # Broader pigment sectors complement the shader's higher-frequency fibers.
    # A radial envelope kills angular singularities near the pupil.
    phase = np.random.default_rng(cfg['seed']).uniform(0., 2.*np.pi, 3)
    grain = (.42*np.sin(6.*theta + phase[0] + .65*r)
             + .33*np.cos(11.*theta + phase[1] - .33*r)
             + .25*np.cos(17.*theta + phase[2] + .29*r))
    grain *= smooth(1.5, 3., r)*smooth(6.45, 5.75, r)
    iris = cfg['iris_gain']*(1. + cfg['iris_variation']*grain)
    iris += .23*np.exp(-((r-3.15)/.53)**2)
    # Preserve the refracted limbal rim. Do not bake a second iris boundary.
    iris = np.clip(iris, 1., 3.5)
    # A continuous tear layer with a slightly wider lobe near the periphery.
    film = cfg['tear_roughness'] + (cfg['edge_roughness']-cfg['tear_roughness'])*smooth(3.9, 6.2, r)
    # The shader independently handles upper-lid and canthus occlusion.
    # Use radial relief and leave the medial direction to the live shader.
    relief = cfg['shadow_relief']*(.84+.16*smooth(4.7, 7.8, r))
    white = cfg['limbus_gain'] + (cfg['sclera_gain']-cfg['limbus_gain'])*smooth(5.1, 7.8, r)
    white -= (white-1.)*.32*smooth(9.1, 13., r)
    values = np.stack([iris, film, relief, white], axis=2)
    low, span = np.array(list(LAYOUT.values())).T
    linear = (values-low)/span
    require(np.isfinite(linear).all() and linear.min() >= -1.e-8 and linear.max() <= 1.+1.e-8,
            'Outside V2 optical range')
    pixel = linear.reshape(bottom-top, ss, right-left, ss, 4).mean((1, 3))
    return np.rint(255.*pixel).astype('u1')


def bake(blob: bytes, k: str, config=None):
    require(k in ('f1', 'm1'), 'Unsupported V15.3 actor')
    cfg = read_json(CONFIG)[k] if config is None else config
    tile = optical_tile(cfg)
    doc, buf = parse(blob)
    pr, = doc['meshes'][0]['primitives']
    mat, = doc['materials']
    require(doc['nodes'][0]['name'] == k and pr['material'] == 0 and
            all(mat['extras'].get(key) is True for key in
                ('age_skin_closeup_v1', 'age_eye_optics_v1', 'age_dermis_v1', 'age_cornea_v2'))
            and mat['pbrMetallicRoughness']['metallicRoughnessTexture']['index'] ==
            mat['occlusionTexture']['index'] == 0 and doc['textures'][0]['source'] == 0,
            'Expected a registered V15.3 optical head')
    check_chart(channel(doc, buf, pr['attributes']['TEXCOORD_0']),
                channel(doc, buf, pr['indices']).reshape(-1, 3))
    orm = read_texture(doc, buf, 0)
    left, top, right, bottom = BOX
    region = orm[top:bottom, left:right]
    old = encode(read_json(OLD)[k])
    require(orm.shape == (SIZE, SIZE, 4) and orm.dtype == np.uint8 and (region == old).all(),
            'Expected the original constant V15.2 optics')
    changed = int((region != tile).any(axis=2).sum())
    region[:] = tile
    buf = texture(doc, buf, 0, orm)
    stats = dict(controls=cfg, box=list(BOX), previous_rgba=old, changed=changed,
                 min_rgba=tile.min((0, 1)).tolist(), max_rgba=tile.max((0, 1)).tolist())
    return repack(doc, buf, {}), stats

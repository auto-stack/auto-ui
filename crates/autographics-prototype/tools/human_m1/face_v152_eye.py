"""V15.2 neutral and animated heads. Only modify the reserved optical ORM tile.

The AGE V12 eye chart uses vertex RGB for sphere radius, pupil radius and
laterality. Leave these unchanged. Four constant coefficients per head feed
the V2 cornea shader. No painted glints, baked shading or illumination maps.
"""
from pathlib import Path

import numpy as np

from face_v11_skin import read_texture, texture
from face_v12_eye import CHART
from mv_measure import read_json
from nose_v5_mesh import parse, channel, repack
from verify import require


CONFIG = Path(__file__).with_suffix('.at')
# Explicit RGBA order. Match lighting_env.wgsl's age_cornea_v2 decoding.
LAYOUT = {'iris_gain': (1., 2.5), 'cornea_roughness': (.125, .14),
          'shadow_relief': (0., 1.), 'sclera_gain': (1., 1.5)}
HALF = .035
SIZE = 1024


def encode(config):
    require(isinstance(config, dict) and config.keys() == LAYOUT.keys(), 'Unknown eye controls')
    values = []
    for key, (lo, span) in LAYOUT.items():
        value = config[key]
        require(type(value) in (float, int) and lo <= value <= lo + span,
                'Invalid optical value ' + key)
        values.append(int(round((value-lo)*255./span)))
    return values


def check_chart(uv, faces):
    # Reject aliased triangles even if their individual vertices miss the tile.
    require(np.isfinite(uv).all(), 'Non-finite UVs')
    eye = (abs(uv-CHART) < .031).all(1)
    require(eye.sum() == 7168, 'Expected two V12 eye charts')
    grouped = eye[faces]
    require(np.array_equal(grouped.any(1), grouped.all(1)), 'Shared eye triangles')
    other = uv[faces[~grouped.any(1)]]
    pad = HALF + 1./SIZE
    overlap = (other.min(1) < CHART+pad).all(1) & (other.max(1) > CHART-pad).all(1)
    require(not overlap.any(), 'Another UV island overlaps the optical tile')


def patch(orm, rgba):
    require(orm.shape == (SIZE, SIZE, 4) and orm.dtype == np.uint8, 'Expected 1024 RGBA ORM')
    origin = np.ceil((CHART-HALF)*SIZE-.5).astype(int)
    end = np.ceil((CHART+HALF)*SIZE-.5).astype(int)
    left, top = origin
    right, bottom = end
    tile = orm[top:bottom, left:right]
    require((tile == [255, 255, 0, 0]).all(), 'Optical tile already in use')
    tile[:] = rgba
    return [*origin.tolist(), *end.tolist()]


def bake(blob: bytes, k: str, config=None):
    require(k in ('f1', 'm1'), 'Unsupported AGE actor')
    cfg = read_json(CONFIG)[k] if config is None else config
    rgba = encode(cfg)
    doc, buf = parse(blob)
    mesh, = doc['meshes']
    pr, = mesh['primitives']
    mat, = doc['materials']
    opts = mat.get('extras', {})
    require(doc['nodes'][0]['name'] == k and pr['material'] == 0
            and all(opts.get(key) is True for key in
                    ('age_skin_closeup_v1', 'age_eye_optics_v1', 'age_dermis_v1'))
            and not opts.get('age_cornea_v2'), 'Expected a registered V14 optical head')
    pbr = mat['pbrMetallicRoughness']
    require(pbr['metallicRoughnessTexture']['index'] == mat['occlusionTexture']['index'] == 0
            and doc['textures'][0]['source'] == 0, 'Unregistered ORM texture')
    check_chart(channel(doc, buf, pr['attributes']['TEXCOORD_0']),
                channel(doc, buf, pr['indices']).reshape(-1, 3))
    orm = read_texture(doc, buf, 0)
    box = patch(orm, rgba)
    opts['age_cornea_v2'] = True
    buf = texture(doc, buf, 0, orm)
    effective = {key: lo + span*code/255. for (key, (lo, span)), code in zip(LAYOUT.items(), rgba)}
    return repack(doc, buf, {}), dict(controls=cfg, effective=effective, rgba=rgba, box=box)

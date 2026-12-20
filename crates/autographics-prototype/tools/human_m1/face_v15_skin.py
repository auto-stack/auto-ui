"""Bounded neutral complexion study. Estimate from training cameras only.

This is an appearance adjustment for the registered studio, not intrinsic
albedo. Preserve the original dermis maps except for sparse pigment accents.
"""
from hashlib import sha256

import numpy as np
from PIL import Image
from scipy.ndimage import gaussian_filter, map_coordinates, maximum_filter

from face_v6_model import surface_component
from face_v8_calibration import source, to_world
from face_v9_camera import camera, viewport, SIDE, FOCAL
from face_v9_inputs import mapped
from face_v11_skin import local_chart, read_texture, texture, X0, Y0, W, H
from face_v12_projection import mesh
from face_v15 import PLAN, CREDIT
from face_v15_appearance import capture
from mv_measure import digest, read_json
from nose_v5_mesh import parse, channel, repack
from surface import smooth
from verify import require

LIMIT = 360


def read(blob, rec):
    v, f = mesh(blob, rec['actor'])
    skin, _, _ = surface_component(v, f, 520)
    doc, b = parse(blob)
    attr = doc['meshes'][0]['primitives'][0]['attributes']
    return doc, b, attr, mapped(rec, v), skin


def band(xyz):
    # Exclude nostrils, eyelids, brows, mouth, hairline and the grazing silhouette.
    x, y, z = np.moveaxis(xyz, -1, 0)
    a = abs(x)
    cheek = (a > 19) & (a < 46) & (y > -22) & (y < 14)
    forehead = (a < 27) & (y > 60) & (y < 72)
    nose = (a < 8) & (y > 2) & (y < 30)
    return (cheek | forehead | nose) & (z > -48)


def sample(rgb, uv):
    xy = np.moveaxis(uv, -1, 0)[::-1]
    return np.stack([map_coordinates(channel, xy, order=1, cval=np.nan)
                     for channel in np.moveaxis(rgb, -1, 0)], axis=-1)


def photo(path, uv):
    # Read the original capture. Sample a small bounding rectangle in memory.
    start = np.floor(uv.min(0)).astype(int)-4
    end = np.ceil(uv.max(0)).astype(int)+4
    with Image.open(path) as im:
        require((start >= 0).all() and (end <= im.size).all(), 'Partially visible training region')
        data = np.asarray(im.crop((*start, *end)).convert('RGB'), dtype=np.float32)
    return sample(data, uv-start)


def pigment(xyz, mask, projections):
    eligible = band(xyz) & (mask > .75)
    samples = []
    for values in projections:
        g = np.zeros_like(mask)
        g[eligible] = values @ [.299, .587, .114]
        def blur(s):
            return gaussian_filter(g, s)/np.maximum(1.e-5, gaussian_filter(eligible.astype(float), s))
        samples.append(blur(2.6)-blur(.57))
    # Require two or more views to agree on a darker local maximum.
    peak = np.median(samples, axis=0)
    candidates = eligible & (peak > 3.) & (maximum_filter(peak, 5) == peak)
    ys, xs = np.nonzero(candidates)
    ids = np.argsort(-peak[ys, xs], kind='stable')[:LIMIT]
    return [[int(xs[i]), int(ys[i]), int(np.rint(min(32., peak[ys[i], xs[i]])))] for i in ids]


def fit(work, pose, blob, write=False, replay=False):
    rec = read_json(work/'face-v9-lab'/'registered'/pose/'anchors.json')
    folder, rig, _, _, _ = source(work/'nose-calibration', pose)
    candidates = sorted((abs(v['yaw']), key) for key, v in rec['training'].items() if v['ok'])
    keys = [key for _, key in candidates[:3]]
    # Most frontal successful training view that fits the fixed 1152px pinhole.
    anchor = None
    for key in keys:
        try:
            viewport(camera(folder, key), rig['scan'])
        except ValueError:
            continue
        anchor = key
        break
    require(anchor in keys and len(keys) == 3 and set(keys) <= set(rig['fit_cameras'])
            and not set(keys) & set(rig['test_cameras']), 'Invalid training split')
    d, b, attr, q, skin = read(blob, rec)
    xyz, mask = local_chart(q, skin, channel(d, b, attr['TEXCOORD_0']).astype(float))
    eligible = band(xyz) & (mask > .75)
    coords = xyz[eligible]
    world = to_world(coords, rig['scan'])
    sources, projections = {}, []
    for key in keys:
        for ext in ('.xmp', '.jpg'):
            file = folder/(key+ext)
            sources[file.name] = digest(file)
            require(sources[file.name] == rig['input_sha256'][file.name], 'Training input changed')
        cam = camera(folder, key)
        observed = photo(folder/(key+'.jpg'), cam.project(world))
        projections.append(observed)
        if key != anchor:
            continue
        stage = work/'face-v8-review/before'
        path = work/'face-v15-lab'/'training'/pose/(key+'.png')
        frame = viewport(cam, rig['scan'])
        info = capture(stage, work/'face-v14-lab/runtime/age-asset.exe', cam, rig['scan'], rec,
                       frame, blob, path, write, replay)
        with Image.open(path) as im:
            ray = (world-cam.C) @ cam.R.T
            uv = SIDE*.5 + FOCAL*ray[:, :2]/ray[:, 2:] - .5
            age = sample(np.asarray(im.convert('RGB'), dtype=np.float32), uv)
        cheeks = (abs(coords[:, 0]) > 24.) & (abs(coords[:, 0]) < 42.) & (abs(coords[:, 1]) < 14.)
        require(cheeks.sum() > 1000 and np.isfinite(age).all(), 'Invalid training samples')
        # A single studio gain, robust to isolated pigmentation and highlights.
        ratio = np.median((observed[cheeks]+8.)/(age[cheeks]+8.), axis=0)
        gain = np.rint(1000.*np.clip(ratio**1.65, .82, 1.57)).astype(int).tolist()
    spots = pigment(xyz, mask, projections)
    return dict(version=PLAN['version'], pose=pose, base=sha256(blob).hexdigest(), credit=CREDIT,
                train=keys, anchor=anchor, sources=sources, frame=info['frame_sha256'],
                gain_milli=gain, marks=spots)


def apply(blob, rec, cfg):
    require(cfg['base'] == sha256(blob).hexdigest() and cfg['pose'] == rec['pose']
            and cfg['version'] == PLAN['version'], 'Unregistered complexion')
    gain = np.asarray(cfg['gain_milli'])
    require(gain.shape == (3,) and gain.dtype.kind == 'i' and np.all((gain >= 820) & (gain <= 1570)),
            'Unbounded training gain')
    d, b, attr, q, skin = read(blob, rec)
    colors = channel(d, b, attr['COLOR_0']).copy()
    w = smooth(-152., -82., q[:, 1])*skin
    colors *= 1. + w[:, None]*(gain*.001 - 1.)
    spots = np.zeros((H, W))
    require(len(cfg['marks']) <= LIMIT, 'Pigment budget')
    for x, y, darkness in cfg['marks']:
        require(all(type(v) is int for v in (x, y, darkness)) and 0 <= x < W and 0 <= y < H
                and 0 < darkness <= 32, 'Invalid pigment mark')
        spots[y, x] = darkness
    contrast = np.clip(gaussian_filter(spots, .91)*.038, 0., .19)
    tex = read_texture(d, b, 2)
    patch = tex[Y0:Y0+H, X0:X0+W, :3]
    patch[:] = np.rint(patch*(1.-contrast[..., None]*[.81, 1., 1.09])).astype('u1')
    b = texture(d, b, 2, tex)
    return repack(d, b, {attr['COLOR_0']: colors.clip(0., 1.)})

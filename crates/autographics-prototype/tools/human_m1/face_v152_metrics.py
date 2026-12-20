"""Paired F1/M1 lighting diagnostics in the V14 1024² bare front shot.

All luma values describe encoded image samples. Neither clipping nor contrast
is a measurement of material reflectance or a stand-alone realism score.
The caller must verify that all four captures share the V14 front camera.
"""
from hashlib import sha256

import numpy as np
from scipy.ndimage import binary_erosion, gaussian_filter

from face_v8_cal_preview import raster
from face_v12_eye import CHART
from face_v12_projection import matrix, mesh, project, rig, SIDE
from mv_measure import rgb
from nose_v5_mesh import parse, channel
from verify import require

LIGHTS = ('studio', 'left', 'right', 'grazing')
# Frozen V14 bare neutral positions+triangles, then the ordered optical UV rows.
PINS = {
    'f1': ('20a5e6724378c895c38cd2a871bfc8eb785a23079b237f7b0ba689efc778bb88',
           'efb78ce99527d4c85e7c66cf25489e1ea2eefda299648b30b395a8cd6547a970'),
    'm1': ('6b63bb588f7707dfc4f602332fe605301f0faf3b9fa070eaaa1a64023c8a7891',
           '0e31924ef3fc1d8e1a629281d3b889ded24d30775661a326723c0e76e3968e83')
}
# Boxes in pixel-edge coordinates, right and bottom exclusive. All paired
# windows are defined on the left of the image and reflected about x=512.
# Brow is between the brow hair and lash bed, lower_lid starts below the rim.
BOXES = dict(bridge=(477, 521, 547, 625), cheek=(309, 572, 391, 649),
             nose_cheek=(358, 569, 488, 621), brow=(362, 455, 425, 479),
             lower_lid=(365, 526, 424, 572))
BANDS = dict(iris=(3.1, 4.8), sclera=(6.8, 10.4))
LUMA = [.2126, .7152, .0722]


def boxes(k):
    require(k in PINS, 'Expected an F1/M1 front camera')
    result = {}
    for key, (x0, y0, x1, y1) in BOXES.items():
        # M1 is 7px higher at eye level. Avoid vertical mixing with the lid rim.
        if key == 'lower_lid' and k == 'm1':
            y0 -= 7
        if key == 'brow' and k == 'm1':
            y1 -= 5
        result[key] = [[x0, y0, x1, y1]]
        if key != 'bridge':
            result[key].append([SIDE-x1, y0, SIDE-x0, y1])
    return result


def eye_pixels(blob, k):
    """Only unobstructed front-shell triangles wholly within each optical band.

    The bands are chart-space proxies, excluding limbus and pupil. These are
    not estimates of the refracted iris boundaries or a detector of eye colour.
    """
    require(k in PINS, 'Unregistered head')
    p, faces = mesh(blob, k)
    doc, b = parse(blob)
    a = doc['meshes'][0]['primitives'][0]['attributes']
    uv = channel(doc, b, a['TEXCOORD_0'])
    globe = (abs(uv-CHART) < .031).all(1)
    geometry = sha256(channel(doc, b, a['POSITION']).tobytes()+faces.tobytes()).hexdigest()
    require(globe.sum() == 7168 and (geometry, sha256(uv[globe].tobytes()).hexdigest()) == PINS[k],
            'Expected fixed V14 bare geometry and gaze')
    xy, z = project(p, matrix(k, rig(k, 0)))
    radius = np.linalg.norm(uv-CHART, axis=1)*500.
    result = {key: [] for key in BANDS}
    tri = xy[faces]-.5
    u, v = (tri[:, 1:]-tri[:, :1]).transpose(1, 0, 2)
    front = u[:, 0]*v[:, 1] < u[:, 1]*v[:, 0]
    lo, hi = tri.min(1), tri.max(1)
    size = (124, 68)
    for x0 in (334, 566):
        origin = np.array([x0, 464])
        active = faces[front & (lo < origin+size).all(1) & (hi >= origin).all(1)]
        shell = active[globe[active].all(1)]

        def depth(subset):
            return raster(xy-origin, z, None, subset, size, depth_only=True)

        scene = depth(active)
        # Include face, eyelashes, tear strips and accessories in the z-test.
        # Stay two pixels inside the aperture to avoid SSAA boundary mixing.
        visible = binary_erosion((scene > 0) & (scene == depth(shell)), iterations=2)
        for name, (a, b) in BANDS.items():
            region = (radius[shell] >= a) & (radius[shell] <= b)
            y, x = np.where(visible & (depth(shell[region.all(1)]) == scene))
            require(len(x) >= 150, 'Insufficient visible optical band '+name)
            result[name].append((y+origin[1], x+origin[0]))
    return result


def distribution(y, peak):
    median, p99 = np.percentile(y, [50., 99.])
    return dict(n=int(y.size), median=float(median), p99=float(p99),
                near_clip_pct=float(100.*np.mean(peak >= 250)),
                clip_pct=float(100.*np.mean(peak == 255)))


def transition(regions, horizontal):
    """From nose outwards, or down from brow and lid, one profile per side."""
    oriented = [strip.T if horizontal else strip for strip in regions]
    profiles = np.stack([np.median(strip, axis=1) for strip in oriented])
    if horizontal:
        profiles[0] = profiles[0, ::-1]
    change = abs(profiles[:, 5:]-profiles[:, :-5])
    return dict(step_p95=float(np.percentile(change, 95.)),
                step_peak=float(change.max()),
                side_delta=(profiles[:, -3:].mean(1)-profiles[:, :3].mean(1)).tolist())


def frame(image, windows, optical):
    require(image.shape == (SIDE, SIDE, 3) and image.dtype == np.uint8,
            'Expected V14 1024 by 1024 RGB front shot')
    y = image @ LUMA
    peak = image.max(2)
    fine = gaussian_filter(y, .52)-gaussian_filter(y, 2.1)
    result = {}
    for key, masks in optical.items():
        parts = [y[mask] for mask in masks]
        stats = distribution(np.concatenate(parts), np.concatenate([peak[mask] for mask in masks]))
        stats['sides'] = [float(np.median(a)) for a in parts]
        result[key] = stats
    for key, rects in windows.items():
        areas = [np.s_[top:bottom, left:right] for left, top, right, bottom in rects]
        strips = [y[a] for a in areas]
        stats = distribution(np.stack(strips), np.stack([peak[a] for a in areas]))
        # Average within-window SDs. A difference between lamp directions or
        # between the two sides of the face must not register as fine detail.
        stats['sides'] = [float(np.median(a)) for a in strips]
        stats['fine_sd'] = float(np.mean([fine[a].std() for a in areas]))
        stats['contrast_sd'] = float(np.mean([a.std() for a in strips]))
        if key == 'bridge':
            stats['highlight'] = stats['p99']-stats['median']
        if key in ('nose_cheek', 'brow', 'lower_lid'):
            stats.update(transition(strips, key == 'nose_cheek'))
        result[key] = stats
    return result


def measure(blob, k, images):
    """Four paths, each shot from the original front camera under one rig."""
    require(set(images) == set(LIGHTS), 'Expected studio, left, right and grazing')
    windows = boxes(k)
    optical = eye_pixels(blob, k)
    lights = {key: frame(rgb(images[key]), windows, optical) for key in LIGHTS}
    response = {}
    for key in (*BANDS, *BOXES):
        # Side shifts reveal left/right relighting even if pooled luma is constant.
        sides = [np.asarray(lights[lamp][key]['sides']) for lamp in ('left', 'right')]
        response[key] = dict(median_range=float(np.ptp([v[key]['median'] for v in lights.values()])),
                             left_minus_right_by_side=(sides[0]-sides[1]).tolist())
    return dict(actor=k, boxes=windows, optical_radius_mm={k: list(v) for k, v in BANDS.items()},
                convention='V14 front. Image left first. Encoded 8-bit Y prime. '
                           'Clipping means any RGB channel. Profile differences span five pixels.',
                lights=lights, response=response)

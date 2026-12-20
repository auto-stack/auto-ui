"""Neutral-only binocular registration using the frozen training observations.

The fit uses projected intersections of the two optical axes with the anterior
shells as proxies for photographic iris landmarks. It is not eye tracking.
Only the AGE v12 eye UV frames change. The existing corneal bulges, surface
normals, lid contacts, pose and lighting remain fixed.
"""
from hashlib import sha256

import numpy as np
from scipy.optimize import least_squares

from face_v8_calibration import RIGS, to_world
from face_v8_eyes import UPPER, LOWER, curve
from face_v9_inputs import mapped
from face_v11_eye import socket
from face_v12_eye import CHART, orbit
from face_v12_projection import mesh
from face_v15 import PLAN
from mv_measure import digest, read_json
from nose_calibrated import camera
from nose_v5_mesh import parse, channel, repack
from verify import require

# Horizontal and vertical aim in degrees, inverse depth in reciprocal metres.
LOW = np.array([-30., -14., 1./3.])
HIGH = np.array([30., 14., 1./.65])
PRIOR = np.array([0., 0., 1./1.3])


def fixation(centers, controls):
    aim = np.asarray(controls)
    require(aim.shape == (3,) and aim.dtype.kind in 'fiu' and
            np.all((LOW <= aim) & (aim <= HIGH)), 'Unbounded gaze controls')
    return centers.mean(0) + (1000./aim[2])*np.r_[np.tan(np.radians(aim[:2])), 1.]


def unit(v):
    return v/np.linalg.norm(v, axis=-1, keepdims=True)


def shell(triangles):
    # For each eye triangle centered at the socket: direction @ inv(T)
    # gives barycentric weights divided by hit distance. No averaging with
    # the back of the eye. Ignore collapsed rows duplicated at the poles.
    valid = abs(np.linalg.det(triangles)) > 1.e-7
    return np.linalg.inv(triangles[valid])


def radius(inverse, direction):
    weights = direction @ inverse
    inside = (weights >= -1.e-9).all(1)
    if inside.any():
        return 1./weights[inside].sum(1).min()
    # The legacy mesh has a tiny opening between the 64 duplicated pole
    # vertices. Extrapolate at most 0.1% of the nearest triangle width.
    scale = weights.sum(1)
    valid = (scale > 0.) & (weights.min(1) >= -.001*scale)
    require(valid.any(), 'Ray missed the eye shell')
    return 1./scale[valid].min()


def describe(blob, pose):
    k = PLAN['cases'][pose]['actor']
    p, f = mesh(blob, k)
    doc, b = parse(blob)
    require(doc['materials'][0]['extras']['age_eye_optics_v1'] is True, 'Expected AGE optics')
    attr = doc['meshes'][0]['primitives'][0]['attributes']
    tex = attr['TEXCOORD_0']
    uv = channel(doc, b, tex).copy()
    eye = (abs(uv-CHART) < .031).all(1)
    signature = sha256()
    for array in (channel(doc, b, attr['POSITION']), f, eye, uv[eye]):
        signature.update(array.tobytes())
    groups, centers, axes, shells = [], [], [], []
    for sign in (-1, 1):
        mask = eye & (sign * p[:, 0] > 0)
        require(mask.sum() == 3584, 'Unregistered corneal chart')
        center, _ = socket(p[mask])
        v = p[mask] - center
        xy = (uv[mask]-CHART)*500.
        plane = np.linalg.lstsq(v, xy, rcond=None)[0]
        require(np.max(abs(v @ plane - xy)) < .001 and
                np.allclose(plane.T @ plane, np.eye(2), atol=.0001), 'Nonrigid eye UV frame')
        axis = unit(np.cross(*plane.T))
        require(axis[2] > .8, 'Reversed optical axis')
        axes.append(axis)
        groups.append(mask)
        centers.append(center)
        shells.append(shell(p[f[mask[f].all(1)]]-center))
    return (p, np.array(centers), np.array(axes), shells, signature.hexdigest(),
            (doc, b, tex, uv, groups))


def training(work, pose):
    src = work/'face-v9-lab'/'registered'/pose/'anchors.json'
    sub, _, rig_hash, _ = RIGS[pose]
    folder = work/'nose-calibration'/sub
    require(digest(src) == PLAN['cases'][pose]['anchors'] and
            digest(folder/'result.json') == rig_hash, 'Changed training registration')
    rec, rig = read_json(src), read_json(folder/'result.json')
    names = rig['fit_cameras']
    require(set(names) == set(rec['training']) and not set(names) & set(rig['test_cameras'])
            and digest(folder/'world.json') == rig['world_sha256'], 'Invalid training cameras')
    cams, targets = {}, []
    for name in names:
        view = rec['training'][name]
        if not view['ok']:
            continue
        for ext in ('.jpg', '.xmp'):
            path = folder/(name+ext)
            require(digest(path) == rig['input_sha256'][path.name], 'Changed calibration input')
        cams[name] = camera(folder, name)
        targets.append([view['points'][eye] for eye in ('eye_l', 'eye_r')])
    require(len(cams) >= 3, 'Insufficient training detections')

    def error(points):
        world = to_world(mapped(rec, points), rig['scan'])
        return np.array([cam.project(world) for cam in cams.values()]) - targets

    return list(cams), error


def poles(centers, shells, axes):
    return np.array([c + d*radius(inv, d) for c, inv, d in zip(centers, shells, axes)])


def solve(centers, shells, error):
    def residual(x):
        axes = unit(fixation(centers, x) - centers)
        # Weak inverse-depth prior curbs implausible near convergence.
        return np.r_[error(poles(centers, shells, axes)).ravel(), 5.*(x[2]-PRIOR[2])]
    fit = least_squares(residual, PRIOR, bounds=(LOW, HIGH), loss='soft_l1', f_scale=5.)
    require(fit.success, 'Binocular optimization failed')
    return np.clip(fit.x.round(6), LOW, HIGH).tolist()


def margins(p, centers, points):
    """Signed frontal vertical clearances to the actual lid guides in mm."""
    result = []
    for sign, center, pt in zip((-1, 1), centers, points):
        local = (p-center)*[sign, 1., 1.]
        x = np.array([sign*(pt[0]-center[0])])
        y = pt[1]-center[1]
        upper, lower = [curve(local, guide[sign], x)[0, 1] for guide in (UPPER, LOWER)]
        require(all(local[g[sign][0], 0] < x[0] < local[g[sign][-1], 0] for g in (UPPER, LOWER))
                and upper > y > lower, 'Optical center behind frontal lid guide')
        result.append([float(upper-y), float(y-lower)])
    return result


def apply(blob, pose, gaze):
    p, centers, _, _, signature, streams = describe(blob, pose)
    require(gaze['pose'] == pose and gaze['geometry_sha256'] == signature,
            'Gaze recipe belongs to another neutral head')
    target = fixation(centers, gaze['controls'])
    doc, b, tex, uv, groups = streams
    for center, group in zip(centers, groups):
        local = orbit(center, target).inv().apply(p[group]-center)
        uv[group] = CHART + local[:, :2]*.002
        require((abs(uv[group]-CHART) < .031).all(), 'Optical UV outside AGE eye tile')
    return repack(doc, b, {tex: uv})


def fit(work, pose, blob):
    p, centers, axes, shells, signature, _ = describe(blob, pose)
    cams, error = training(work, pose)
    controls = solve(centers, shells, error)
    target = fixation(centers, controls)
    recipe = dict(pose=pose, geometry_sha256=signature, controls=controls,
                  training_cameras=cams, target_mm=target.tolist(),
                  focus_z_mm=1000./controls[2], depth_at_limit=controls[2] in (LOW[2], HIGH[2]))
    out = apply(blob, pose, recipe)
    after, pivot, directions, _, _, _ = describe(out, pose)
    require(np.array_equal(p, after) and np.array_equal(centers, pivot), 'Moved eye geometry')
    endpoints = centers + directions*((target[2]-centers[:, 2])/directions[:, 2])[:, None]
    recipe['max_aim_error_mm'] = float(np.max(np.linalg.norm(endpoints-target, axis=1)))
    require(recipe['max_aim_error_mm'] < .004, 'Missed shared target')
    for key, rays in (('before', axes), ('after', directions)):
        points = poles(centers, shells, rays)
        distance = np.linalg.norm(error(points), axis=2)
        recipe[key] = dict(axes=rays.tolist(), train_mean_px=float(distance.mean()),
                           eye_means_px=distance.mean(0).tolist(), residual_px=distance.tolist(),
                           front_lid_clearance_mm=margins(p, centers, points))
    return recipe

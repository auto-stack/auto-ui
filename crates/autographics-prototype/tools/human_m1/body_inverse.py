"""Small, replayable silhouette corrections for the registered AGE review poses.

Observations are normalized spans of a dressed figure, not body measurements.
X and Z coefficients are local scale deltas; leg_length is a fraction of total
stature. All deformations precede outfit construction, UV splitting and posing.
"""

import math
from numbers import Real

import numpy as np
from scipy.optimize import least_squares
from scipy.spatial import cKDTree

from surface import hm08, smooth

ADULTS = ("f1", "f2", "m1", "m2")
TRACKSUITS = ("c1", "c2", "s1", "s2")
TORSO = ("chest", "waist", "hip")
LEGS = ("knee", "calf")
# Broad segmentation sanity checks, not anthropometric ranges.
WINDOWS = {"shoulder": (.16, .39), "chest": (.073, .295), "waist": (.068, .28),
           "hip": (.075, .30), "knee": (.032, .124), "calf": (.032, .12),
           "crotch_y": (.41, .62), "elbow_y": (.255, .415), "wrist_y": (.36, .56),
           "arm_span": (.245, .78), "stance": (.044, .32)}


def pose_limits(key):
    if key in TRACKSUITS:
        # S1's forearm starts only ~13 mm from the flank in the registered
        # pose. Reserve clearance for the thickness of the sleeve.
        return dict(arm_span=.010 if key=="s1" else .029, stance=.026)
    return dict(arm_span=.060, stance=.038)


def limits(key):
    if key not in ADULTS + TRACKSUITS:
        raise ValueError("Unknown review identity")
    covered = key in TRACKSUITS
    out = dict(shoulder=.022 if covered else .065,
               leg_length=.005 if covered else .015, arm_length=.012 if covered else .035)
    for part in TORSO + LEGS:
        if part in TORSO:
            x, z = (0., 0.) if covered else (.067, .037)
        else:
            x, z = (.018, .012) if covered else (.064, .052)
        out[part+"_x"], out[part+"_z"] = x, z
    return out


def _number(value):
    return isinstance(value, Real) and not isinstance(value, bool) and math.isfinite(value)


def _damping(t):
    if not _number(t) or not 0 <= t <= 1:
        raise ValueError("Damping must be finite and in [0,1]")
    return float(t)


def fit(key, before, target, damping=1.):
    """Fit bounded local scale changes, keeping unsupported axes exactly zero.

    The shoulder span includes the upper arms. The sagittal shoulder span
    mostly describes arm posture and is not fitted. A second view can support
    or veto an uncertain lower-leg observation through the tracksuit.
    """
    caps = limits(key)
    damping = _damping(damping)
    covered = key in TRACKSUITS
    observations = {}
    reasons = {}
    pose_caps = pose_limits(key)
    pose = dict.fromkeys(pose_caps, 0.)

    def pair(view, name):
        a, b = [data.get(view, {}).get(name) for data in (before, target)]
        lo, hi = WINDOWS[name]
        if all(_number(t) and lo <= t <= hi for t in (a, b)):
            return float(a), float(b)
        return None

    # Reject merged legs, an included forearm, and strongly different poses.
    # Keep a floor on each axis' uncertainty for rasterized outlines.
    for part in ("shoulder",) + TORSO + LEGS:
        front = pair("front", part)
        side = pair("side", part)
        if covered and part in TORSO:
            reasons[part] = "covered"
            continue
        if not front or abs(math.log(front[1]/front[0])) > .36:
            reasons[part] = "missing_or_outlying_front"
            continue
        dx = front[1]/front[0]-1.
        if part == "shoulder":
            observations[part] = (dx, .036 if covered else .027)
            continue
        if side and part in TORSO and any(z > .96*x for x, z in zip(front, side)):
            side = None
        dz = side[1]/side[0]-1. if side else None
        if dz is not None and abs(dz) > (.21 if part in TORSO else .31):
            dz = None
        if covered and (dz is None or abs(dx-dz) > .14 or dx*dz < 0):
            reasons[part] = "covered_views_disagree"
            continue
        observations[part+"_x"] = (dx, .035 if covered else .024)
        if dz is not None:
            observations[part+"_z"] = (dz, .054 if part in TORSO or covered else .031)
        else:
            reasons[part+"_z"] = "missing_or_occluded_side"

    anchors = {}
    for name in pose:
        row = pair("front", name)
        if row and abs(row[1]-row[0]) <= (.34 if name=="arm_span" else .15):
            anchors[name] = row[1]-row[0]
        else:
            reasons[name] = "missing_or_outlying_pose"

    # A single image row is insufficient to calibrate a shape axis.
    # Exclude all head dimensions and held-out views from the optimization.
    if len({axis.split("_")[0] for axis in observations}) < 2 and len(anchors)<2:
        observations.clear()
        reasons["all"] = "insufficient_independent_levels"
    else:
        split = pair("front", "crotch_y")
        if split and abs(split[0]-split[1]) <= (.024 if covered else .049):
            observations["leg_length"] = (split[0]-split[1], .008 if covered else .006)
        else:
            reasons["leg_length"] = "missing_or_outlying_split"
        elbow, wrist = pair("front", "elbow_y"), pair("front", "wrist_y")
        if elbow and wrist and min(w-e for w, e in zip(wrist, elbow)) > .055:
            upper = (elbow[1]-.20)/(elbow[0]-.20)-1.
            arm = (wrist[1]-.20)/(wrist[0]-.20)-1.
            if abs(arm-upper) < .055 and abs(arm) < .095:
                observations["arm_length"] = (arm, .033)
        if "arm_length" not in observations:
            reasons["arm_length"] = "missing_or_inconsistent_arm_landmarks"

    coeff = dict.fromkeys(caps, 0.)
    if observations:
        names = list(observations)
        scale = np.array([caps[n] for n in names])
        desired, noise = np.array(list(observations.values())).T
        # Weak local regularization limits hourglass/accordion distortions.
        # Couple paired views only if both were measured, never impute depth.
        adjacent = [("chest", "waist"), ("waist", "hip"), ("knee", "calf")]
        pairs = [(a+s, b+s) for a, b in adjacent for s in ("_x", "_z")]
        pairs += [(p+"_x", p+"_z") for p in TORSO + LEGS]
        pairs = [(names.index(i), names.index(j)) for i, j in pairs if i in names and j in names]

        def residual(unit):
            response = unit*scale
            smoothness = [(response[i]-response[j])/.081 for i, j in pairs]
            return np.r_[(response-desired)/noise, unit, smoothness]

        result = least_squares(residual, np.zeros(len(names)), bounds=(-1., 1.), loss="soft_l1")
        if not result.success:
            raise ValueError("Contour optimizer did not converge")
        coeff.update(zip(names, (result.x*scale*damping).tolist()))
    for name, diff in anchors.items():
        if name == "arm_span" and damping:
            # The fitted shoulder already moves the hands on both sides.
            diff -= .244*coeff["shoulder"]/damping
        cap = pose_caps[name]
        pose[name] = float(np.clip(.86*diff, -cap, cap)*damping)
    return dict(version=1, key=key, damping=damping, coefficients=coeff,
                pose=pose, pose_limits=pose_caps, pose_observations=list(anchors),
                limits=caps, observations=list(observations), skipped=reasons)


def _field(v, cage, protected, c):
    """Continuous deformation in common HM08 material coordinates.

    The arm is outstretched in the correspondence cage, even when the actual
    wrist overlaps a hip in profile. The same field supports the diagnostic
    T pose and the dressed A pose without moving their extremities together.
    """
    x, y = cage[:, :2].astype(float).T
    ax = np.abs(x)
    height = np.ptp(v[:, 1])
    u = (v[:, 1].max()-v[:, 1])/height
    d = np.zeros_like(v, dtype=float)
    # Only laterally displaced shoulders drag the arms. No changes to the
    # cervical chain, including the regions used by the turn/jaw probes.
    # The registered A pose has closely spaced opposing faces at the axilla.
    # Transport that patch rigidly; shear can invert its narrowest quads.
    shoulder = smooth(.053, .165, ax)*smooth(1.195, 1.339, y)
    shoulder *= 1.-smooth(1.415, 1.474, y)*smooth(.181, .096, ax)
    d[:, 0] = np.sign(x)*shoulder*c["shoulder"]*.122*height
    trunk = (1.-smooth(1.22, 1.34, y)*smooth(.112, .173, ax))*smooth(1.461, 1.34, y)
    for name, a, mid, b in (("chest", .195, .275, .365),
                             ("waist", .275, .365, .448),
                             ("hip", .365, .448, .587)):
        w = smooth(a, mid, u)*smooth(b, mid, u)*trunk
        d[:, 0] += w*c[name+"_x"]*v[:, 0]
        d[:, 2] += w*c[name+"_z"]*(v[:, 2]-.016*height)
    # Keep soles fixed and taper the vertical translation to zero near the
    # ribs; the knee follows a fraction of the same pelvis translation.
    d[:, 1] = c["leg_length"]*height*smooth(.127, .846, y)*smooth(1.30, .968, y)
    for sign in (-1, 1):
        # Local axes from the posed ring centres. Scaling around x=0 here
        # would separate the legs instead of changing a single leg's span.
        leg = (sign*x>0) & (y<.69)
        for name, a, mid, b in (("knee", .593, .720, .805), ("calf", .720, .805, .915)):
            w = smooth(a, mid, u)*smooth(b, mid, u)*leg
            band = v[leg & (abs(u-mid)<.022)]
            if not len(band):
                raise ValueError("Unregistered lower limb")
            center = (band.min(axis=0)+band.max(axis=0))*.5
            for k, axis in ((0, "_x"), (2, "_z")):
                d[:, k] += w*c[name+axis]*(v[:, k]-center[k])
        # Translate each ring with the local bone, including a rigid hand
        # offset beyond the wrist. The elbow flexion plane is unchanged.
        s = sign*x
        support = smooth(1.22, 1.36, y)
        levels = (.188, .475, .731)
        roots = [np.median(v[(abs(s-t)<.021) & (support>.95)], axis=0) for t in levels]
        for j in (0, 1):
            start = .25 if j == 0 else levels[j]
            progress = np.clip((s-start)/(levels[j+1]-start), 0., 1.)
            d += (c["arm_length"]*progress*support)[:, None]*(roots[j+1]-roots[j])
    d[protected] = 0.
    return d


def _pose_field(v, cage, pose):
    """Rotate the arms about the shoulders and translate each foot in X only."""
    x, y = cage[:, :2].T.astype(float)
    height = np.ptp(v[:, 1])
    d = np.zeros_like(v, dtype=float)
    d[:, 0] = .5*height*pose["stance"]*np.sign(x)*smooth(.83, .159, y)
    for sign in (-1, 1):
        s = sign*x
        arm = (s>.22) & (y>1.32)
        pivot = np.median(v[(abs(s-.188)<.021) & (y>1.36)], axis=0)
        tip = v[np.argmax(sign*v[:, 0])]
        radius = sign*(tip[0]-pivot[0])
        drop = pivot[1]-tip[1]
        # Invert the hand's horizontal projection instead of scaling the limb.
        reach = np.hypot(radius, drop)
        wanted = radius+.5*height*pose["arm_span"]
        angle = np.arcsin(np.clip(wanted/reach, -1, 1))-np.arctan2(radius, drop)
        angle = np.clip(angle, -.123, .123) if pose["arm_span"] else 0.
        radial, dy = sign*(v[:, 0]-pivot[0]), v[:, 1]-pivot[1]
        # Keep the axillary fold fixed. The distal arm, wrist and finger
        # rings all receive the same rigid transform, preserving bend angles.
        strength = smooth(.230, .35, s)*arm
        d[:, 0] += sign*strength*((np.cos(angle)-1)*radial-np.sin(angle)*dy)
        d[:, 1] += strength*(np.sin(angle)*radial+(np.cos(angle)-1)*dy)
        if np.min((v+d)[(s>0) & (y<.16), 0]*sign) < .012:
            raise ValueError("Stance closes the foot gap; retry with lower damping")
    if pose["arm_span"] < 0:
        moved = v+d
        distal = (abs(x)>.38) & (y>1.30)
        gap = cKDTree(moved[y<1.28]).query(moved[distal])[0].min()
        if gap < .007:
            raise ValueError("Insufficient arm clearance; retry with lower damping")
    return d


def _move_joints(b, cage, d):
    x, y = cage[:, :2].T
    # Joint helpers are inside the surface. Transport by the displaced ring
    # near the corresponding landmark, not by nearest point in a posed mesh.
    for sign, side in ((1, "left"), (-1, "right")):
        for name, level in (("shoulder", .188), ("elbow", .475), ("wrist", .731)):
            ring = (np.abs(sign*x-level)<.021) & (y>1.36)
            b[side+"_"+name] = b[side+"_"+name]+np.mean(d[ring], axis=0)
        for name, level in (("hip", .918), ("knee", .505), ("ankle", .091)):
            ring = (sign*x>0) & (np.abs(y-level)<.024)
            b[side+"_"+name] = b[side+"_"+name]+np.mean(d[ring], axis=0)
    b["pelvis"] = b["pelvis"]+np.mean(d[np.abs(y-.94)<.022], axis=0)


def apply(b, h, params, damping=1.):
    """Return independent copies. Replay uses the already damped coefficients.

    Optional extra damping facilitates a trial; re-run fit with the accepted
    net damping before saving the final replay parameters.
    """
    key = params["key"]
    caps = limits(key)
    c = params["coefficients"]
    pose_caps = pose_limits(key)
    pose = params.get("pose", dict.fromkeys(pose_caps, 0.))
    t = _damping(damping)
    if pose.keys()!=pose_caps.keys() or any(not _number(val) or abs(val)>pose_caps[k]
                                             for k, val in pose.items()):
        raise ValueError("Untrusted or excessive pose correction")
    if params.get("version") != 1 or c.keys() != caps.keys():
        raise ValueError("Unsupported inverse shape schema")
    if any(not _number(val) or abs(val)>caps[k] for k, val in c.items()):
        raise ValueError("Untrusted or excessive inverse coefficients")
    if ("v_age" in b) != (key in ADULTS):
        raise ValueError("Body registration does not match the age cohort")
    cage, faces, *_ = hm08()
    for mesh in (b, h):
        if not np.array_equal(mesh["faces"], faces) or mesh["v"].shape != cage.shape:
            raise ValueError("Expected corresponding HM08 coordinates")
    def clone(mesh):
        return {k: v.copy() if isinstance(v, np.ndarray) else v for k, v in mesh.items()}

    body, head = clone(b), clone(h)
    c = {k: val*t for k, val in c.items()}
    pose = {k: val*t for k, val in pose.items()}
    if not any(c.values()) and not any(pose.values()):
        return body, head
    protected = np.asarray(h["neck_blend"])>0
    d = _field(h["v"], cage, protected, c)
    if any(pose.values()):
        # Keep the diagnostic T pose unposed. The live v and all its action
        # targets share one identical additive displacement.
        d += _pose_field(h["v"]+d, cage, pose)
    for name in ("v", "mouth", "smile"):
        if name in h:
            head[name] = h[name]+d
    body["v"] = b["v"]+d
    if "v_age" in b:
        body["v_age"] = b["v_age"]+_field(b["v_age"], cage, protected, c)
    _move_joints(body, cage, d)
    if not np.isfinite(d).all() or np.ptp(head["v"][:, 1]) != np.ptp(h["v"][:, 1]):
        raise ValueError("Invalid inverse shape or changed height")
    def area_vectors(mesh):
        q = mesh["v"][faces]
        return np.cross(q[:, 2]-q[:, 0], q[:, 3]-q[:, 1])

    if np.any(np.sum(area_vectors(h)*area_vectors(head), axis=1) < 0):
        raise ValueError("Inverse shape inverted a source quad; retry with lower damping")
    return body, head


def metrics(b0, b1, key=None, h0=None, h1=None):
    """V2 mesh proxies. Pass both heads to include the registered face volume.

    Measuring the two bodies alone still gives comparable girths, but a
    different absolute volume. No inferred girths for the tracksuit cohort.
    """
    if (h0 is None) != (h1 is None):
        raise ValueError("Pass either both or neither of the registered heads")
    covered = "v_age" not in b0
    if key is not None and (key not in ADULTS + TRACKSUITS or covered != (key in TRACKSUITS)):
        raise ValueError("Wrong metric cohort")
    cage, faces, *_ = hm08()
    tape = None
    if not covered:
        # sculpt sets up the shared offline research imports.
        import sculpt
        from body_fit import Tape
        tape = Tape(faces)
        # Filter triangle edges by *correspondence*. The registered HM08 arms
        # are horizontal above y=1.30 and the feet are below y=.20.
        core = (cage[:, 1] > .56) & (cage[:, 1] < 1.265)
        tape.edges = tape.edges[:, core[tape.edges].all(axis=0)]
    result = dict(girth_policy="covered" if covered else "adult_torso_hull",
                  volume_surface="body" if h0 is None else "registered_head")
    for suffix, body, head in (("before", b0, h0), ("after", b1, h1)):
        v = body["v"] if head is None else head["v"]
        if tape is not None:
            values, extra = tape.read(v, body)
            girths = values[2:].tolist()
            volume = extra["volume_m3"]
        else:
            girths = None
            tri = np.concatenate((faces[:, [0, 1, 2]], faces[:, [0, 2, 3]]))
            a, b, c = v[tri].transpose(1, 0, 2)
            volume = abs(np.einsum("ij,ij->", a, np.cross(b, c))/6)
        result[f"height_{suffix}_mm"] = float(1000*np.ptp(v[:, 1]))
        result[f"volume_{suffix}_m3"] = float(volume)
        result[f"volume_proxy_{suffix}_kg"] = float(980*volume)
        result[f"waist_hip_{suffix}_mm"] = girths
    return result

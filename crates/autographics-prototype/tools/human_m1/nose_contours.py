"""Dense projections for an isolated nose slot. No fitting, rendering or I/O.

The original six-view observer selects all anchors. The supplementary curves
use identical accepted slots and segmentation thresholds. Ratios describe
projected dark regions and silhouettes, not physical openings.
"""
from itertools import product

import numpy as np
from scipy import ndimage as nd

import nose_measure as baseline


RAYS = 48
PROFILE_STEPS = 64
PROFILE_SIGMA = .04  # Fraction of the vertical tip-to-fold span.
THRESHOLDS = (.28, .24, .32)
EDGE_LEVELS = (13., 9., 17.)


def _recover(field, centers):
    """Recover v1 seeds without changing v1 or fitting the comparison target."""
    h, w = field.shape
    size = min(h, w)
    dark = nd.uniform_filter(field, max(3, round(.15*size))) - field
    peaks = nd.maximum_filter(dark, max(3, round(.05*size))) == dark
    y, x = np.nonzero(peaks & (dark > 8.))
    keep = (x > .19*w) & (x < .81*w) & (y > .31*h) & (y < .76*h)
    candidates = np.column_stack((x[keep], y[keep]))
    candidates = candidates[np.argsort(-dark[y[keep], x[keep]], kind="stable")[:24]]
    split = np.linalg.norm(centers[1]-centers[0])
    near = [candidates[np.linalg.norm(candidates-c, axis=1) < .65*split] for c in centers]
    for p, q in product(*near):
        if q[0]-p[0] < 15:
            continue
        r = round(.45*np.linalg.norm(p-q))
        seeds = [baseline._core(field, seed, r) for seed in (p, q)]
        if seeds[1][0]-seeds[0][0] < 15:
            continue
        result = baseline._pair(field, seeds, THRESHOLDS[0])
        if result is not None and np.allclose(result[1], centers, atol=1e-7, rtol=0.):
            return seeds
    return None


def _radius(uv, ruler):
    """Area-equivalent radius for each outward ray, in centre-distance units.

    Integrate area in angular sectors instead of selecting only the farthest
    point. Concavities and holes therefore reduce the occupied area. Nine
    quadrature samples per pixel reduce aliasing on the small frontal rims.
    """
    weights = np.zeros(RAYS)
    for dx, dy in product((-1/3, 0., 1/3), repeat=2):
        x, y = uv[:, 0]+dx, uv[:, 1]+dy
        origin = (x == 0.) & (y == 0.)
        # The exact centre has no preferred azimuth.
        weights += origin.sum()/RAYS
        theta = np.arctan2(y[~origin], x[~origin])
        pos = theta * (RAYS / (2*np.pi))
        left = np.floor(pos).astype(int)
        frac = pos-left
        weights += np.bincount(left % RAYS, 1.-frac, minlength=RAYS)
        weights += np.bincount((left+1) % RAYS, frac, minlength=RAYS)
    # Periodic smoothing sigma = one sector (7.5 degrees). Area is conserved.
    area = nd.gaussian_filter1d(weights/9., 1., mode="wrap")
    return np.sqrt(area * RAYS / np.pi) / ruler


def _radii(field, seeds, threshold):
    d = np.linalg.norm(np.subtract(*seeds))
    holes = [baseline._component(field, seed, d, threshold) for seed in seeds]
    if any(h is None for h in holes):
        return None
    delta = holes[1][1]-holes[0][1]
    ruler = np.linalg.norm(delta)
    if ruler < 1.:
        return None
    ex = delta/ruler
    axes = np.column_stack((ex, [-ex[1], ex[0]]))
    # Flip only the horizontal coordinate of the screen-left component.
    # Both signatures run from the outer side towards the bottom, then in.
    return np.stack([_radius(((xy-center) @ axes)*[sign, 1], ruler)
                     for (xy, center), sign in zip(holes, (-1, 1))])


def _profile(edge, threshold, anchors):
    """Threshold crossing at subpixel X, followed by smoothing in physical ruler units."""
    if not anchors["ok"]:
        return None
    tip = int(anchors["points"]["tip"][1])
    span = int(anchors["ruler_px"])
    sigma = PROFILE_SIGMA*span
    if sigma < 1.:
        return None
    x = np.argmax(edge > threshold, axis=1)
    valid = (x > .055*edge.shape[1]) & (x < .84*edge.shape[1])
    pad = int(np.ceil(3*sigma))
    if tip-span-pad < 0 or tip+span+pad >= len(x) or not valid[tip-span-pad:tip+span+pad+1].all():
        return None
    y = np.arange(tip-span-pad, tip+span+pad+1)
    right = x[y]
    lo, hi = edge[y, right-1], edge[y, right]
    crossing = right - 1 + (threshold-lo)/(hi-lo)
    smooth = nd.gaussian_filter1d(crossing, sigma, truncate=3.)
    samples = np.interp(tip+span*np.linspace(-1., 1., PROFILE_STEPS+1), y, smooth)
    return (samples-samples[PROFILE_STEPS//2])/span


def _turns(curve):
    """Seven signed turns between eight secants, each 1/4 ruler tall."""
    slope = 4.*np.diff(curve[::PROFILE_STEPS//8])
    return np.degrees(np.diff(np.arctan(slope)))


def _mae(a, b):
    return float(np.mean(np.abs(a-b)))


def _missing(view, reason):
    return dict(ok=False, view=view, reason=reason, stability=0., error=None)


def describe(image, view):
    """Describe one original RGB uint8 slot, using top-left pixel coordinates."""
    ref = baseline.measure(image, view)
    if not ref["ok"]:
        return _missing(view, ref["reason"])
    grey = image.astype(float) @ [.2126, .7152, .0722]
    if view == "profile":
        w = grey.shape[1]
        bg = np.median(grey[:, round(.015*w):round(.055*w)])
        edge = nd.gaussian_filter1d(grey, max(1., .002*w), axis=1)
        curves = [_profile(edge, bg+t, baseline._contour(edge, bg+t)) for t in EDGE_LEVELS]
    else:
        field = nd.gaussian_filter(grey, max(.75, min(grey.shape)*.0025))
        centers = np.array([ref["points"][k] for k in ("center_l", "center_r")])
        seeds = _recover(field, centers)
        if seeds is None:
            return _missing(view, "unmatched_v1_component")
        curves = [_radii(field, seeds, t) for t in THRESHOLDS]
    if any(c is None or not np.isfinite(c).all() for c in curves):
        return _missing(view, "incomplete_contour")
    primary = curves[0]
    spread = max(_mae(primary, c) for c in curves[1:])
    result = dict(ok=True, view=view, reason="", points=ref["points"], ruler=ref["ruler"],
                  ruler_px=ref["ruler_px"], curve=primary.tolist(), threshold_mae=spread,
                  stability=float(ref["confidence"]*np.exp(-spread/.04)))
    if view == "profile":
        result.update(turns_deg=_turns(primary).tolist(), sigma_per_ruler=PROFILE_SIGMA)
    else:
        result.update(mirror_mae=_mae(*primary), sigma_deg=360./RAYS)
    return result


def compare(reference, subject):
    """Compare like views. Error and asymmetry are fractions, turns are degrees.

    'error' is the MAE of all normalized samples. For openings 'asymmetry'
    compares the full signed left-minus-right signatures. For profiles
    'curvature_deg' compares integrated turns, not pointwise second derivatives.
    A failed view never contributes a zero score.
    """
    view = reference["view"]
    if view != subject["view"]:
        return _missing(view, "view_mismatch")
    for d in (reference, subject):
        if not d["ok"]:
            return _missing(view, d["reason"])
    shape = (PROFILE_STEPS+1,) if view == "profile" else (2, RAYS)
    a, b = [np.asarray(d["curve"], float) for d in (reference, subject)]
    if (a.shape != shape or b.shape != shape or not np.isfinite([a, b]).all()
            or reference["ruler"] != subject["ruler"]):
        return _missing(view, "incompatible_contours")
    result = dict(ok=True, reason="", view=view, ruler=reference["ruler"], error=_mae(a, b),
                  stability=min(reference["stability"], subject["stability"]),
                  threshold_mae=reference["threshold_mae"]+subject["threshold_mae"])
    if view == "profile":
        result["curvature_deg"] = _mae(_turns(a), _turns(b))
    else:
        result["asymmetry"] = _mae(a[0]-a[1], b[0]-b[1])
    return result

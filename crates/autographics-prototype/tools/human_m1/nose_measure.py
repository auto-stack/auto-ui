"""Offline measurements of an isolated nose study in a single, upright slot.

All dimensions describe projected dark components or the visible contour, never
a physical aperture, skin colour or world-space length. No image output or I/O.
"""
from itertools import combinations
import numpy as np
from scipy import ndimage as nd
from scipy.signal import find_peaks


VIEWS = ("front", "left", "profile", "right", "low", "base")


def _miss(view, reason):
    return dict(view=view, ok=False, reason=reason, features={}, points={}, units={},
                confidence=0., ruler_px=None)


def _component(grey, seed, d, fraction):
    """Connected dark region relative to its own annulus, excluding other holes."""
    x, y = seed
    r = int(np.ceil(.67*d))
    x0, y0 = max(0, x-r), max(0, y-r)
    patch = grey[y0:y+r+1, x0:x+r+1]
    dy, dx = np.ogrid[:patch.shape[0], :patch.shape[1]]
    radius = ((dx+x0-x)**2 + (dy+y0-y)**2)/d**2
    annulus = patch[(radius > .30**2) & (radius < .49**2)]
    if len(annulus) < 20:
        return None
    floor = grey[y, x]
    contrast = float(np.percentile(annulus, 65) - floor)
    if contrast < 9.:
        return None
    labels, _ = nd.label(patch <= floor + fraction*contrast)
    yy, xx = np.nonzero(labels == labels[y-y0, x-x0])
    if (len(xx) < 16 or 0 in (xx.min(), yy.min()) or
            xx.max() == patch.shape[1]-1 or yy.max() == patch.shape[0]-1):
        return None
    xy = np.column_stack([xx + x0, yy + y0])
    extent = np.ptp(xy, axis=0) + 1
    if np.any(extent < 3) or len(xy) / np.prod(extent) < .30:
        return None
    return xy, xy.mean(axis=0)


def _pair(grey, seeds, fraction):
    d = np.linalg.norm(np.subtract(*seeds))
    holes = [_component(grey, seed, d, fraction) for seed in seeds]
    if any(h is None for h in holes):
        return None
    left, right = (h[1] for h in holes)
    delta = right-left
    ruler = np.linalg.norm(delta)
    if not .74*d < ruler < 1.27*d or abs(delta[1]) > ruler*.27:
        return None
    # Project onto the centre line and its perpendicular. Positive tilt
    # means that the outer end of the long axis points down on either side.
    ex = delta/ruler
    frame = np.column_stack((ex, [-ex[1], ex[0]]))
    features, inner = {}, []
    for (xy, center), side, sign in zip(holes, "lr", (-1, 1)):
        uv = (xy-center) @ frame
        cov = uv.T @ uv / len(uv) + np.eye(2)/12.
        width, height = 4*np.sqrt(np.diag(cov))/ruler
        if not (.07 < width < .85 and .035 < height < .75):
            return None
        features["width_"+side] = float(width)
        features["height_"+side] = float(height)
        inner.append(np.max(-sign*uv[:, 0]) + .5)
        vals, axes = np.linalg.eigh(cov)
        if vals[1] > 1.35*vals[0]:
            vx, vy = axes[:, 1]
            angle = np.degrees(np.arctan2(vy, sign*vx))
            features["tilt_"+side] = float((angle+90.) % 180. - 90.)
    gap = 1.-sum(inner)/ruler
    if not .05 < gap < .95:
        return None
    for name in ("width", "height"):
        lo, hi = features[name+"_l"], features[name+"_r"]
        features[name] = (lo+hi)*.5
    features["gap"] = float(gap)
    return features, np.stack([left, right]), float(ruler)


def _core(field, seed, radius):
    x, y = seed
    x0, y0 = max(0, x-radius), max(0, y-radius)
    patch = field[y0:y+radius+1, x0:x+radius+1]
    low = patch.min()
    dy, dx = np.nonzero(patch <= low+.12*(np.median(patch)-low))
    return round(x0+dx.mean()), round(y0+dy.mean())


def _openings(grey, view):
    h, w = grey.shape
    size = min(h, w)
    field = nd.gaussian_filter(grey, max(.75, size*.0025))
    # Seed search uses relative darkness only. Rank by proximity to the
    # central nose and contrast, never by a target geometry or target score.
    dark = nd.uniform_filter(field, max(3, round(.15*size))) - field
    peaks = dark == nd.maximum_filter(dark, max(3, round(.05*size)))
    yy, xx = np.nonzero(peaks & (dark > 8.))
    valid = (xx > .19*w) & (xx < .81*w) & (yy > .31*h) & (yy < .76*h)
    candidates = sorted(zip(xx[valid].tolist(), yy[valid].tolist()),
                        key=lambda p: -dark[p[1], p[0]])[:24]
    scores = []
    for p, q in combinations(candidates, 2):
        (x, y), (u, v) = sorted((p, q))
        dx = u-x
        if not max(15, .045*w) < dx < .46*w or abs(y-v) > .26*dx:
            continue
        cx, cy = (x+u)/(2*w), (y+v)/(2*h)
        if abs(cx-.5) > .16 or not x-.12*dx < .5*w < u+.12*dx:
            continue
        proximity = ((cx-.5)/.10)**2 + ((cy-.5)/.20)**2
        score = np.sqrt(dark[y, x]*dark[v, u]) * np.exp(-proximity)
        scores.append((score, ((x, y), (u, v))))
    found = []
    for score, seeds in sorted(scores, reverse=True)[:8]:
        radius = round(.45*np.linalg.norm(np.subtract(*seeds)))
        seeds = [_core(field, p, radius) for p in seeds]
        if seeds[1][0]-seeds[0][0] < 15:
            continue
        result = _pair(field, seeds, .28)
        if result is None:
            continue
        f, centers, ruler = result
        # Apply asymmetry screening to the main estimate. On the perturbed
        # thresholds check stability directly instead of imposing a second
        # cutoff on the ratio of two noisy estimates.
        balance = min(min(f[k+"_l"], f[k+"_r"])/max(f[k+"_l"], f[k+"_r"])
                      for k in ("width", "height"))
        if balance < 1./2.4:
            continue
        if any(np.linalg.norm(centers-c, axis=1).max() < .10*ruler for _, c, *_ in found):
            continue
        trials = [_pair(field, seeds, threshold) for threshold in (.24, .32)]
        if any(x is None for x in trials):
            continue
        drift = max(np.linalg.norm(c-centers, axis=1).max()/ruler for _, c, _ in trials)
        err = max(abs(t[k]/f[k]-1.) for t, _, _ in trials for k in f if not k.startswith("tilt"))
        if drift > .06 or err > .45:
            continue
        for k in ("tilt_l", "tilt_r"):
            if k in f and any(k not in t or abs(t[k]-f[k]) > 15 for t, _, _ in trials):
                del f[k]
        found.append((score, centers, ruler, f, float(drift), float(err), balance))
    if not found:
        return _miss(view, "no_stable_pair")
    if len(found) > 1 and found[1][0] > .88*found[0][0]:
        return _miss(view, "ambiguous_pairs")
    _, centers, ruler, f, drift, err, balance = found[0]
    units = {k: "degrees_outward_down" if k.startswith("tilt") else "per_center_distance" for k in f}
    return dict(ok=True, reason="", view=view, features=f, units=units,
                points=dict(center_l=centers[0].tolist(), center_r=centers[1].tolist()),
                ruler_px=ruler, ruler="opening_center_distance", center_drift=drift,
                relative_spread=err, side_balance=balance,
                confidence=float(balance*np.exp(-drift/.06-err/.45)))


def _contour(edge, threshold):
    h, w = edge.shape
    xs = np.argmax(edge > threshold, axis=1)
    valid = (xs > .055*w) & (xs < .84*w)
    if valid.sum() < .55*h:
        return _miss("profile", "insufficient_contour")
    y = np.arange(h)
    x = nd.gaussian_filter1d(np.interp(y, y[valid], xs[valid]), max(1., .006*h))
    tips = find_peaks(-x, prominence=.025*w)[0]
    folds = find_peaks(x, prominence=.008*w)[0]
    options = []
    for tip in tips:
        if not .32*h < tip < .72*h:
            continue
        below = folds[folds > tip]
        if not len(below):
            continue
        base = below[0]
        span, depth = base-tip, x[base]-x[tip]
        if not .055*h < span < .31*h or not .28 < depth/span < 2.5:
            continue
        if tip-span < 0 or not valid[tip-span:base+1].all():
            continue
        options.append((depth, int(tip), int(base)))
    if len(options) != 1:
        return _miss("profile", "ambiguous_or_missing_tip")
    depth, tip, base = options[0]
    span = base-tip
    f = dict(projection=float(depth/span), bridge=float((x[tip-span]-x[tip])/span),
             underside=float((x[tip+round(.5*span)]-x[tip])/span))
    points = {name: [float(x[t]), t] for name, t in
              (("tip", tip), ("base", base), ("bridge", tip-span))}
    return dict(ok=True, reason="", view="profile", features=f, points=points,
                ruler_px=span, ruler="tip_to_base_vertical", coverage=float(valid.mean()),
                units={k: "per_tip_to_base_vertical" for k in f})


def _profile(grey):
    """Estimate the left-facing contour against the dark studio backdrop."""
    w = grey.shape[1]
    border = grey[:, round(.015*w):round(.055*w)]
    level = float(np.median(border))
    if level > 100 or np.percentile(abs(border-level), 85) > 12:
        return _miss("profile", "no_left_matte")
    edge = nd.gaussian_filter1d(grey, max(1., .002*w), axis=1)
    result = _contour(edge, level+13.)
    if not result["ok"]:
        return result
    checks = [_contour(edge, level+t) for t in (9., 17.)]
    if not all(c["ok"] for c in checks):
        return _miss("profile", "unstable_profile")
    drift = max(np.linalg.norm(np.subtract(c["points"][k], result["points"][k]))
                for c in checks for k in ("tip", "base")) / result["ruler_px"]
    if drift > .12:
        return _miss("profile", "unstable_profile")
    result.update(center_drift=float(drift), confidence=float(result["coverage"]*np.exp(-drift/.12)))
    return result


def measure(image, view):
    """Read one centered close-up, in uint8 RGB, origin at slot top left.

    Front, low and base use second-moment ellipse spans normalized by
    inter-centre distance. Tilt is omitted for round or unstable components.
    Profile uses horizontal setbacks per vertical tip-to-fold distance.
    Confidence is a threshold-stability heuristic, not an accuracy estimate.
    Compare like camera angles only. Oblique shots are qualitative.
    """
    if view not in VIEWS:
        raise ValueError("Unknown nose view")
    if not isinstance(image, np.ndarray) or image.dtype != np.uint8 or image.ndim != 3 or image.shape[2] != 3:
        raise ValueError("Expected H x W x 3 uint8 RGB")
    if min(image.shape[:2]) < 80:
        return _miss(view, "slot_too_small")
    if view in ("left", "right"):
        return _miss(view, "oblique_qualitative_only")
    grey = image.astype(float) @ [.2126, .7152, .0722]
    if view == "profile":
        return _profile(grey)
    return _openings(grey, view)

"""Fixed-frame diagnostics on held frontal rays of the V8 1 mm raster.

The orbit and cheek are depth windows from V12–V14. Their XY coordinates
are fixed by sampling and give no independent lateral landmark positions.
The nasal proxy is the foremost held sample in a central box. Its true
apex may fall in a training tile. Relative errors subtract the projected
proxy per model, keeping the same rays and row heights throughout.

The two diagonal supports use only the sparse frontal surface. They miss
occluded geometry and are not full-mesh silhouettes or calibrated views.
"""
import numpy as np


# Inclusive |x| and y bounds. Exclude the lateral ICP registration strips.
WINDOWS = dict(orbit=(18, 40, 18, 35), cheek=(28, 43, -28, -5))


def _stats(values, reference):
    delta = values - reference
    return dict(scan_mean_mm=float(reference.mean()), model_mean_mm=float(values.mean()),
                bias_mm=float(delta.mean()), mae_mm=float(np.abs(delta).mean()),
                p95_mm=float(np.percentile(np.abs(delta), 95)))


def measure(grids, held):
    """Return JSON-safe paired summaries in mm. Missing evidence yields None."""
    held = np.asarray(held)
    if held.shape != (201, 201) or held.dtype != np.bool_:
        raise ValueError('Expected a boolean 201 by 201 holdout mask')
    if 'scan' not in grids or len(grids) < 2:
        raise ValueError('Expected scan and at least one candidate')

    y, x = np.nonzero(held)
    x, y = x - 100, y - 100
    xy = np.column_stack((x, y))
    z = {}
    for key, grid in grids.items():
        grid = np.asarray(grid)
        if grid.shape != (201, 201, 3) or grid.dtype.kind not in 'fiu':
            raise ValueError('Invalid raster for ' + key)
        samples = grid[held]
        if not np.array_equal(samples[:, :2], xy):
            raise ValueError('Changed millimetre frame for ' + key)
        z[key] = samples[:, 2].astype(float)
    common = np.logical_and.reduce([np.isfinite(depth) for depth in z.values()])
    models = {key: {} for key in grids if key != 'scan'}
    coverage = {}

    def record(name, requested, shared, usable):
        coverage[name] = dict(requested=int(requested), shared=int(shared), usable=bool(usable))

    # A missing sample may hide the maximum. Require the entire held patch,
    # including support within 2 mm of the origin. Break ties nearest centre.
    tip = (abs(x) <= 8) & (abs(y) <= 8)
    radius2 = x*x + y*y
    ok = common[tip].all() and (radius2[tip] <= 4).any() and tip.sum() >= 4
    record('tip', tip.sum(), (common & tip).sum(), ok)
    tips = {key: None for key in grids}
    if ok:
        for key, depth in z.items():
            ids = np.flatnonzero(tip & (depth == depth[tip].max()))
            i = ids[np.argmin(radius2[ids])]
            tips[key] = [int(x[i]), int(y[i]), float(depth[i])]
    for key, model in models.items():
        model['tip_delta_xyz_mm'] = np.subtract(tips[key], tips['scan']).tolist() if ok else None

    def compare(name, values, x_sign=0):
        # V14 uses (-x+z)/sqrt(2) for +45 and (x+z)/sqrt(2) for -45.
        def relative(k):
            tx, _, tz = tips[k]
            return values[k] - (x_sign*tx + tz)/np.hypot(x_sign, 1.)

        for key, model in models.items():
            model[name] = dict(
                absolute=_stats(values[key], values['scan']) if values else None,
                relative_to_tip=_stats(relative(key), relative('scan')) if values and ok else None)

    for name, (a, b, lo, hi) in WINDOWS.items():
        wanted = (abs(x) >= a) & (abs(x) <= b) & (y >= lo) & (y <= hi)
        valid = wanted & common
        usable = (x[valid] < 0).any() and (x[valid] > 0).any() and valid.sum() >= .98*wanted.sum()
        record(name, wanted.sum(), valid.sum(), usable)
        compare(name, {k: v[valid] for k, v in z.items()} if usable else None)

    # A single missing ray can change the support of a whole row. Never let
    # one version win by evaluating its maximum over a smaller candidate set.
    rows = []
    heights = range(-28, 36)
    for height in heights:
        ids = np.flatnonzero((y == height) & (abs(x) <= 49))
        if common[ids].all() and (x[ids] < 0).any() and (x[ids] > 0).any():
            rows.append(ids)
    usable = len(rows) >= .98*len(heights)
    record('yaw_rows', len(heights), len(rows), usable)
    for name, sign in [('plus45', -1), ('minus45', 1)]:
        values = {k: np.array([(sign*x[i] + v[i]).max() for i in rows])/np.sqrt(2.)
                  for k, v in z.items()} if usable else None
        compare(name, values, sign)

    return dict(protocol='Held 1 mm frontal rays. Model minus scan. Sparse diagonal supports only.',
                windows_absx_y_mm={k: list(v) for k, v in WINDOWS.items()},
                tip_xyz_mm=tips, coverage=coverage, models=models)

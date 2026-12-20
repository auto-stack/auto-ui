"""Bake original adult silhouette controls for the AGE HM08 rest cage.

Usage: python age-hm08-shapes.py INPUT.hmq [NEW_OUTPUT.hms]
Requires NumPy and SciPy. Without an output path only run the checks.
These are authored shape targets, not scans or population measurements.
"""
from hashlib import sha256
from pathlib import Path
import json
import struct
import sys

import numpy as np
from scipy.interpolate import PchipInterpolator
from scipy.spatial import cKDTree


SOURCE = "5aa5556e0ee951fff6599c06d7565f623c030ab31d022dd072622b51f9262972"
UNITS = 100_000  # signed 10 micrometre steps

# Silhouette offsets in mm at cross sections in the standard 1.80 m frame.
# Each target has independent widths, anterior and posterior depths, lateral
# thigh / calf relief, sleeve volume and local scapular or gluteal relief.
TORSO = [785, 880, 950, 1030, 1115, 1185, 1270, 1340, 1410, 1475, 1520]
LEG = [180, 250, 345, 415, 505, 595, 690, 780, 865, 930]
ARM = [140, 202, 256, 332, 402, 477, 556, 620, 665]
TARGETS = {
    "athletic": (
        [0, 4, 2, -6, -13, -4, 16, 26, 21, 10, 0],
        [0, 1, -5, -13, -16, -9, 3, 11, 8, 5, 0],
        [0, 5, 7, 3, -1, 3, 10, 13, 12, 5, 0],
        [0, 3, 10, 5, 1, 7, 13, 9, 2, 0],
        [0, 11, 15, 14, 9, 2, 8, 4, 0],
        [11, 8, 6, 6, 4],
    ),
    "stocky": (
        [0, 18, 27, 37, 43, 39, 29, 19, 14, 8, 0],
        [0, 13, 23, 42, 54, 44, 28, 17, 10, 6, 0],
        [0, 12, 21, 22, 21, 17, 13, 12, 10, 4, 0],
        [0, 6, 10, 11, 7, 11, 17, 19, 9, 0],
        [0, 6, 11, 12, 10, 6, 9, 5, 0],
        [2, 3, 6, 2, 2],
    ),
    "slender": (
        [0, -9, -17, -20, -24, -23, -19, -16, -12, -6, 0],
        [0, -7, -13, -23, -27, -26, -21, -15, -8, -4, 0],
        [0, -5, -11, -11, -9, -7, -9, -9, -7, -3, 0],
        [0, -5, -10, -7, -3, -8, -13, -13, -6, 0],
        [0, -5, -10, -10, -8, -3, -7, -3, 0],
        [-2, -1, -3, -2, -1],
    ),
    "curvy": (
        [0, 23, 36, 17, -13, -19, -6, 5, 2, -3, 0],
        [0, 4, 8, 1, -13, -13, 5, 13, 4, 1, 0],
        [0, 14, 22, 6, -6, -7, 0, 3, 2, 0, 0],
        [0, 0, 3, 2, -1, 3, 11, 18, 11, 0],
        [0, -2, -3, -3, -3, -2, -2, -1, 0],
        [5, 1, 9, 2, 0],
    ),
    "broad": (
        [0, 1, 6, 10, 13, 23, 36, 43, 37, 15, 0],
        [0, 1, 3, 3, 1, 3, 8, 10, 12, 4, 0],
        [0, 0, 4, 6, 7, 11, 16, 19, 15, 8, 0],
        [0, 1, 5, 3, 2, 4, 6, 6, 2, 0],
        [0, 14, 16, 10, 6, 2, 4, 2, 0],
        [5, 7, 2, 3, 2],
    ),
}


def read(path):
    raw = path.read_bytes()
    if sha256(raw).hexdigest() != SOURCE:
        raise ValueError("shape library requires the pinned HMQ1 cage")
    _, n, faces, uv = struct.unpack_from("<4sIII", raw)
    p = np.frombuffer(raw, "<f4", n * 3, 256).reshape(n, 3).astype(float)
    ids = np.frombuffer(raw, "u1", n * 4, 256 + 12 * n).reshape(n, 4)
    weights = np.frombuffer(raw, "<u2", n * 4, 256 + 16 * n).reshape(n, 4) / 65535.
    quads = np.frombuffer(raw, "<u2", faces * 4, 256 + 24 * n + 4 * uv).reshape(faces, 4)
    return p, ids, weights, quads.astype(np.int32)


def smooth(low, high, v):
    t = np.clip((v - low) / (high - low), 0., 1.)
    return t * t * (3. - 2. * t)


def bell(v, center, radius):
    return np.exp(-((v - center) / radius) ** 2)


def curve(knots, values, at):
    return PchipInterpolator(knots, values)(np.clip(at, knots[0], knots[-1]))


def sculpt(p, ids, weights, quads, controls):
    # Work on the real cage. The section profiles prescribe displacements
    # around the fixed bone axes, never a change to bone lengths or origins.
    lateral, front, back, thigh, sleeve, relief = controls
    pectoral, scapula, glute, quad, peak = relief
    signed, y, z = p.T * 1000.
    x = np.abs(signed)
    side = np.sign(signed)
    width = np.interp(y, TORSO, [165, 162, 158, 152, 136, 125, 150, 168, 184, 195, 165])
    axis = np.interp(y, TORSO, [15, 8, 9, 22, 35, 47, 40, 30, 15, 5, 0])
    depth = z - axis
    trunk = 1. - smooth(125, 293, x)
    dx = trunk * (x / width) * curve(TORSO, lateral, y)
    dz = trunk * depth / 102. * np.where(depth > 0, curve(TORSO, front, y),
                                         curve(TORSO, back, y))
    dz += trunk * smooth(15, 72, depth) * pectoral * bell(y, 1335, 68) * bell(x, 84, 60)
    dz -= trunk * smooth(15, 70, -depth) * (
        scapula * bell(y, 1372, 88) * bell(x, 99, 60)
        + glute * bell(y, 934, 78) * bell(x, 86, 72))

    # Distinguish the two legs by signed offset from the femur. Medial
    # expansion fades before the vertex can cross the sagittal plane.
    leg_z = np.interp(y, [90, 505, 919], [-22, 28, 0])
    medial = smooth(6, 66, x)
    leg = curve(LEG, thigh, y)
    dx += leg * (x - 93.) / 67. * medial
    dz += leg * (z - leg_z) / 78.
    dz += quad * (bell(y, 687, 118) * bell(x, 103, 53) * smooth(25, 56, z - leg_z)
                  - 0.7 * bell(y, 358, 73) * bell(x, 112, 43) * smooth(8, 62, leg_z - z))

    # Shoulder/arm weights constrain the sleeve in the axillary fold. Use
    # the existing attachment regions instead of selecting a second shell.
    own = np.sum(weights * np.isin(ids, [5, 6, 7, 9, 16, 17, 18, 20]), axis=1)
    arm = curve(ARM, sleeve, x) * smooth(1305, 1402, y) * (0.4 + 0.6 * own)
    dy = arm * np.clip((y - 1456.) / 43., -1.3, 1.2)
    dy += peak * bell(x, 324, 75) * smooth(1450, 1487, y)
    dz += arm * np.clip(z / 46., -1.25, 1.25)
    dz += peak * bell(x, 557, 68) * smooth(1, 39, z) * own
    field = np.stack((side * dx, dy, dz), axis=1)

    # Fair along the oriented cage edges. This lets nearby vertices on the
    # same shell move together without diffusing across the thigh gap.
    a, b = quads.ravel(), np.roll(quads, -1, axis=1).ravel()
    count = np.bincount(a, minlength=len(p))[:, None]
    for _ in range(3):
        sums = np.zeros_like(field)
        np.add.at(sums, a, field[b])
        field = 0.76 * field + 0.24 * sums / count
    mask = smooth(175, 245, y) * (1. - smooth(1482, 1526, y)) * (1. - smooth(605, 656, x))
    # Never bind a shape displacement to any hand or digit.
    hand = ((ids == 10) | (ids == 21) | (ids >= 30)) & (weights > 0.)
    mask[hand.any(axis=1)] = 0.
    return field * mask[:, None] / 1000.


def subdivision(points, faces):
    """One Catmull-Clark step over every shape at once, for verification."""
    n = len(points)
    corners = np.stack((faces, np.roll(faces, -1, axis=1)), axis=2).reshape(-1, 2)
    edges, index, valence = np.unique(np.sort(corners, axis=1), axis=0,
                                      return_inverse=True, return_counts=True)
    if not np.all(valence == 2):
        raise ValueError("expected closed cage")
    index = index.reshape(-1)
    centers = points[faces].mean(axis=1)
    edge_points = points[edges].sum(axis=1)
    np.add.at(edge_points, index, np.repeat(centers, 4, axis=0))
    edge_points *= 0.25
    sums = np.zeros_like(points)
    a, b = corners.T
    np.add.at(sums, a, np.repeat(centers, 4, axis=0) + points[a] + points[b])
    d = np.bincount(a, minlength=n)[:, None, None]
    original = (sums / d + (d - 3.) * points) / d
    edge = n + len(centers) + index.reshape(-1, 4)
    middle = n + np.repeat(np.arange(len(faces))[:, None], 4, axis=1)
    result = np.stack((faces, edge, middle, np.roll(edge, 1, axis=1)), axis=2)
    return np.concatenate((original, centers, edge_points)), result.reshape(-1, 4)


def check(points, faces):
    # For all convex mixtures, each projected triangle area is a quadratic
    # form. Checking its symmetric coefficients covers the full weight simplex.
    neutral = points[:, 0]
    fixed = (np.abs(neutral[:, 0]) >= .69) | (neutral[:, 1] <= .12) | (neutral[:, 1] >= 1.56)
    if np.max(np.abs(points[fixed] - neutral[fixed, None])) > 1e-9:
        raise ValueError("distal or facial anchor moved")
    if np.any(points[:, :, 0] * neutral[:, None, 0] < -1e-14):
        raise ValueError("crossed the midsagittal plane")
    worst = 1.
    for start in range(4):
        i, j, k = faces[:, [start, (start + 1) % 4, (start + 2) % 4]].T
        u, v = points[j] - points[i], points[k] - points[i]
        normal = np.cross(u[:, 0], v[:, 0])
        scale = np.sum(normal * normal, axis=1)
        if np.any(scale <= 0):
            raise ValueError("degenerate source face")
        for a in range(points.shape[1]):
            for b in range(a, points.shape[1]):
                cross = (np.cross(u[:, a], v[:, b]) + np.cross(u[:, b], v[:, a])) / 2
                ratio = np.sum(normal * cross, axis=1) / scale
                if not np.isfinite(ratio).all() or ratio.min() < .10:
                    raise ValueError(f"fold at {faces[ratio.argmin()]} / shapes {a},{b}: {ratio.min()}")
                worst = min(worst, float(ratio.min()))
    return worst


def bake(path):
    p, ids, weights, faces = read(path)
    distance, opposite = cKDTree(p).query(p * [-1, 1, 1])
    if distance.max() > 1e-7 or np.any(opposite[opposite] != np.arange(len(p))):
        raise ValueError("asymmetric source cage")
    targets = np.stack([sculpt(p, ids, weights, faces, spec) for spec in TARGETS.values()], axis=1)
    targets = (targets + targets[opposite] * [-1, 1, 1]) * 0.5
    quantized = np.rint(targets * UNITS)
    if np.abs(quantized).max() > 32767:
        raise ValueError("shape exceeds i16 displacement range")
    decoded = quantized / UNITS
    positions = np.concatenate((p[:, None], p[:, None] + decoded), axis=1)
    coarse = check(positions, faces)
    fine = check(*subdivision(positions, faces))
    use = np.flatnonzero(quantized.any(axis=(1, 2)) & ((p[:, 0] > 0) | (opposite == np.arange(len(p)))))
    data = bytearray(struct.pack("<4sIIII", b"HMS1", len(p), len(TARGETS), len(use), UNITS))
    data += bytes.fromhex(SOURCE)
    for name in TARGETS:
        data += struct.pack("<8s", name.encode("ascii"))
    for i in use:
        data += struct.pack("<HH", i, opposite[i])
        data += quantized[i].astype("<i2").tobytes()
    print(json.dumps({"bytes": len(data), "sha256": sha256(data).hexdigest(),
                      "mirror_pairs": len(use), "minimum_area_coefficients": [coarse, fine],
                      "peak_mm": dict(zip(TARGETS, np.round(np.linalg.norm(decoded, axis=2).max(axis=0) * 1000, 2))) }))
    return data


if __name__ == "__main__":
    if len(sys.argv) not in (2, 3):
        raise SystemExit("usage: age-hm08-shapes.py INPUT.hmq [NEW_OUTPUT.hms]")
    data = bake(Path(sys.argv[1]))
    if len(sys.argv) == 3:
        with Path(sys.argv[2]).open("xb") as f:
            f.write(data)

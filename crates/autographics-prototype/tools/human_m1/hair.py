"""Optional sculpted hair on the fitted HM08 study heads. Lengths in metres."""
import numpy as np
from scipy.spatial import ConvexHull

from surface import normalize, normals, smooth


def geometry(case, ctrl):
    """Return a welded scalp and combed locks, with linear vertex colour."""
    if 18 <= case["age"] <= 60:
        return tuple(np.empty((0, 3), dtype=t) for t in (float, float, float, int))
    style = 2 * int(case["age"] > 60) + int(case["sex"] == "male")
    bob, crop, wave, short = (style == i for i in range(4))
    eyes = ctrl[[66, 21, 6850, 6805]].mean(0)
    ears = ctrl[[5478, 12077]]
    height = ctrl[:, 1].max() - eyes[1]
    width = np.ptp(ears[:, 0]) * .5
    origin = np.array([eyes[0], eyes[1] + .135 * height, ears[:, 2].mean() - .007])

    # Omit the nose, pinnae and lower face from the radial support surface.
    x, y, z = (ctrl - origin).T
    ear = (abs(x) > .83 * width) & (y < 0.) & (abs(z) < .041)
    scalp = (y > -.72 * height) & (abs(x) < 1.35 * width) & ((z < .038) | (y > .001))
    planes = ConvexHull((ctrl - origin)[scalp & ~ear]).equations
    dual = (planes[:, :3] / -planes[:, 3:]).T

    # A common crown pole and a periodic azimuth prevent normal seams.
    columns, rings = 160, 33
    u = np.arange(columns) * (2 * np.pi / columns) - np.pi
    a = np.r_[0., np.tile(u, rings)]
    t = np.r_[0., np.repeat(np.arange(1, rings + 1) / rings, columns)]
    grid = np.arange(1, len(t)).reshape(rings, columns)
    neighbour = np.roll(grid, -1, axis=1)
    faces = [np.column_stack((np.zeros(columns, int), grid[0], neighbour[0]))]

    def strips(left, right):
        i, j = left[:, :-1].ravel(), right[:, :-1].ravel()
        k, l = left[:, 1:].ravel(), right[:, 1:].ravel()
        faces.extend([np.column_stack((i, k, l)), np.column_stack((i, l, j))])

    strips(grid[None], neighbour[None])
    edge = grid[-1]

    # Each lock follows the same head projection. Vary root, width, tip and
    # trajectory while keeping the edges inset into the continuous support.
    locks, rows, sides = 52, 17, 6
    rng = np.random.default_rng(123 + style)
    i, f, w = np.meshgrid(np.arange(locks), np.linspace(0., 1., rows),
                          np.linspace(-1., 1., sides), indexing="ij")
    grid = np.arange(len(t), len(t) + i.size).reshape(i.shape)
    strips(grid[:, :, :-1], grid[:, :, 1:])
    start = rng.uniform(.055, .30, locks)[i]
    end = rng.uniform(.93, 1.04 if crop else 1.01, locks)[i]
    taper = np.sin(np.pi * f)
    centre = (i + rng.uniform(-.18, .18, locks)[i]) * (2 * np.pi / locks) - np.pi
    offset = .05 * np.sin(6 * f + i) * taper
    a = np.r_[a, (centre + offset + .075 * (.14 + taper**.5) * w).ravel()]
    t = np.r_[t, (start + (end - start) * f).ravel()]
    relief = (.0035, .0055, .006, .0026)[style] * (1 - w*w) * taper**.55
    lift = np.r_[np.zeros(len(t) - i.size), (relief - .001).ravel()]

    # Temple and ear notches use the same angular frame across all four rigs.
    phi = np.arccos(np.cos(a))
    fringe = (1.32, 1.29, .94, .78)[style]
    limit = np.interp(phi, [0., .64, .97, 1.12, 1.23, 1.35, 1.65, 1.89, 2.2, np.pi],
                      [fringe, fringe, 1.19, 1.35, 1.81, 1.56, 1.54, 1.78, 2.13, 2.30])
    if bob:
        limit -= .31 * np.exp(-((a - .37) / .26)**2)
    if short:
        limit -= .12 * np.exp(-((phi - .70) / .22)**2)
    limit += (.032, .078, .052, .027)[style] * (np.sin(17 * a) + .51 * np.cos(26 * a))
    theta = limit * t
    sweep = (-.27, .24, -.28, .39)[style] * np.sin(np.pi * t)
    if wave:
        sweep += .09 * np.sin(5*a + 12*t) * np.sin(np.pi*t)
    angle = a + sweep
    # Offset the part from the skull apex so locks sweep across the forehead.
    part = (.28, -.21, .24, -.32)[style]
    ray = normalize(np.column_stack((np.sin(theta)*np.sin(angle) + part*(1-t),
                                     np.cos(theta), np.sin(theta)*np.cos(angle) + .20*(1-t))))
    radius = np.concatenate([1. / (chunk @ dual).max(axis=1)
                             for chunk in np.array_split(ray, 16)])
    strand = np.sin(25*a + 4*t) + .54*np.sin(43*a - 6*t)
    volume = (.011, .016, .019, .007)[style] * (1. - .36*t)
    volume += (.0013, .0020, .0027, .0009)[style] * strand * smooth(0., .36, t)
    if wave:
        volume += .004 * np.sin(9*a + 13*t) * smooth(0., .31, t)
    depth = (volume + .0015) * smooth(1., .88, t) - .0015 + lift
    # The convex support bridges the hollow just below the occiput.
    # Return short cut ends to the actual nape, including the outer locks.
    if not bob:
        depth -= .019 * smooth(1.70, 2.2, phi) * smooth(.88, .99, t)
    p = ray * (radius + depth)[:, None]
    if bob:
        # Roll the bottom edge back towards the nape behind the jaw.
        rear = smooth(1.14, 1.43, phi)
        hem = smooth(.86, 1., t)
        r = (1.39 * width + lift + .002*strand) * (1 - .16*hem)
        lower = np.column_stack((r*np.sin(angle), -height*(1.21*t - .10) + .003*strand,
                                 1.12*r*np.cos(angle) + .013*smooth(2.0, 1.4, phi)))
        p += (lower - p) * (rear * smooth(.47, 1., t))[:, None]

    tint = np.array([[.048, .042, .041], [.046, .043, .042],
                     [.25, .245, .239], [.31, .305, .30]])[style]
    value = 1 + (.13*strand + .085*np.sin(67*a + 2.4*t)) * smooth(0., .22, t)
    if short:
        value += .20 * smooth(.65, 1.5, phi)
    if bob:
        # The bob hangs clear of the neck. Give the hem an inner surface
        # so its underside also renders with back-face culling enabled.
        lower = p[edge] * [.85, .98, .85]
        inside = p[edge] * [.36, .70, .42]
        inner = np.arange(len(p), len(p) + 2*columns).reshape(2, columns)
        grid = np.vstack([edge, inner])
        strips(grid[None], np.roll(grid, -1, axis=1)[None])
        p = np.vstack([p, lower, inside])
        value = np.r_[value, .84*value[edge], .67*value[edge]]
    tri = np.vstack(faces)
    return p + origin, normals(p, tri), value[:, None]*tint, tri

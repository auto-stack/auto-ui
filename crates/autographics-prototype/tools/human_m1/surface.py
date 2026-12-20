"""M1 offline compiler. Authoritative positions are in metres, before clothing or UV splits."""
from pathlib import Path
import hashlib
import numpy as np
from scipy.sparse import coo_matrix

CAGE = Path(__file__).resolve().parents[2] / "src/asset3d/human/hm08.hmq"
HASH = "5aa5556e0ee951fff6599c06d7565f623c030ab31d022dd072622b51f9262972"


def hm08():
    blob = CAGE.read_bytes()
    if hashlib.sha256(blob).hexdigest() != HASH:
        raise ValueError("This mapping requires the original HMQ1 topology")
    n, nf, nt = np.frombuffer(blob, "<u4", 3, 4).astype(int)
    p = np.frombuffer(blob, "<f4", n * 3, 256).reshape(n, 3)
    joint = np.frombuffer(blob, "u1", n * 4, 256 + n * 12).reshape(n, 4)
    weight = np.frombuffer(blob, "<u2", n * 4, 256 + n * 16).reshape(n, 4) / 65535.
    uv = np.frombuffer(blob, "<u2", nt * 2, 256 + n * 24).reshape(nt, 2) / 65535.
    faces, tex = np.frombuffer(blob, "<u2", nf * 8, 256 + n * 24 + nt * 4).reshape(2, nf, 4)
    uv[:, 1] = 1 - uv[:, 1]
    return p, faces.astype(int), uv[tex], joint, weight


def smooth(lo, hi, x):
    t = np.clip((x - lo) / (hi - lo), 0., 1.)
    return t * t * (3. - 2. * t)


def mix(a, b, t):
    return a + (b - a) * t[:, None]


def normalize(v):
    return v / np.maximum(np.linalg.norm(v, axis=1, keepdims=True), 1.e-12)


def normals(v, faces):
    p = v[faces]
    if faces.shape[1] == 4:
        cross = np.cross(p[:, 2] - p[:, 0], p[:, 3] - p[:, 1])
    else:
        cross = np.cross(p[:, 1] - p[:, 0], p[:, 2] - p[:, 0])
    n = np.zeros_like(v)
    for idx in faces.T:
        np.add.at(n, idx, cross)
    return normalize(n)


def neighbours(faces, n):
    a, b = faces.ravel(), np.roll(faces, -1, axis=1).ravel()
    return coo_matrix((1. / np.bincount(a, minlength=n)[a], (a, b)), shape=(n, n)).tocsr()


def refine(data, f, uv):
    """Catmull-Clark for all welded attributes. UV corners are face-varying."""
    n, m = len(data), len(f)
    a, b = f.ravel(), np.roll(f, -1, axis=1).ravel()
    key = np.minimum(a, b) * n + np.maximum(a, b)
    edges, inv, counts = np.unique(key, return_inverse=True, return_counts=True)
    if not np.all(counts == 2) or np.any(a == b):
        raise ValueError("Expected closed manifold source")
    inv = inv.ravel()
    center = data[f].mean(axis=1)
    deg = np.bincount(a, minlength=n)[:, None]
    old = np.zeros_like(data)
    np.add.at(old, a, data[b] + np.repeat(center, 4, axis=0))
    old = (old / deg + (deg - 2.) * data) / deg
    epos = data[edges // n] + data[edges % n]
    np.add.at(epos, inv, np.repeat(center, 4, axis=0))
    indices = n + inv.reshape(-1, 4)
    centers = np.repeat(np.arange(m) + n + len(edges), 4)
    quads = np.stack((a, indices.ravel(), centers, np.roll(indices, 1, axis=1).ravel()), axis=1)
    mid = (uv + np.roll(uv, -1, axis=1)) * .5
    tex = np.stack((uv, mid, np.repeat(uv.mean(1, keepdims=True), 4, axis=1),
                    np.roll(mid, 1, axis=1)), axis=2)
    return np.vstack([old, .25 * epos, center]), quads, tex.reshape(-1, 4, 2)


def dressed(v, cage, face, arm):
    """Opaque exercise top, trousers and soft shoes on the visible surface.
    Underlying clothed regions are replaced. No separate undressed mesh is exported.
    """
    y = cage[:, 1]
    wrist = smooth(.72, .739, np.abs(cage[:, 0])) * arm
    radius = np.hypot(cage[:,0], .97*(cage[:,2]-.007))
    neckline = np.minimum(1.51-y,radius-.072)
    torso = smooth(-.006,.009,np.maximum.reduce([neckline,1.435-y,np.abs(cage[:,0])-.108])) * (1. - wrist)
    shoes = smooth(.145, .11, y)
    hip = smooth(.72, .87, y) * smooth(1.13, .96, y)
    top = smooth(.922, .945, y)
    tint = np.tile([.50, .475, .44], (len(v), 1))
    shirt = np.array([.255, .292, .32])
    pants = np.array([.10, .126, .152])
    edge = smooth(.0, .007, np.abs(y - .970))
    col = mix(pants[None, :], shirt[None, :], top.clip(0, 1)) * (.74 + .26 * edge[:, None])
    col = mix(col, np.array([.16, .17, .18]), shoes)
    fitted = mix(tint, col, torso)
    # Filter local curvature inside the garment, leaving hands and exposed neck alone.
    n = normals(v, face)
    adj = neighbours(face, len(v))
    freq = np.zeros_like(v)
    soft = v.copy()
    for i in range(13):
        soft = .55 * soft + .45 * (adj @ soft)
        if i == 2:
            freq = soft - v
    soft = soft - v
    core = (1 - arm) * smooth(1.50, 1.33, y) * smooth(.81, 1.13, y)
    inset = mix(freq * .7, soft, np.maximum.reduce([hip, shoes, core]))
    # Limit shrinkage on sparse areas of the body.
    inset *= np.minimum(1, .012 / np.maximum(1.e-8, np.linalg.norm(inset, axis=1)))[:, None]
    drape = .005 + hip * .006 + .004 * core + shoes * .004
    p = v + torso[:, None] * (inset + drape[:, None] * n)
    groin = smooth(.078, .012, np.abs(cage[:, 0])) * hip
    p[:, 0] *= 1. - .25 * groin
    # A jersey bridges the front between the two chest panels. Estimate the
    # outer fabric profile with a soft envelope in horizontal slices.
    panel = ((1.046 < y) & (y < 1.48) & (v[:,2] > .03) &
             (np.abs(cage[:,0]) < .198) & (arm < .25))
    front = p[panel]
    xy = front[:, :2]
    distance = np.square((xy[:,None] - xy) / np.array([.063,.049])).sum(axis=2)
    w = np.exp(-distance * .62)
    # Area weighting avoids high density loops ruling the whole fit.
    w /= np.maximum(w.sum(axis=0), .01)
    w /= w.sum(axis=1,keepdims=True)
    envelope = .022*np.log(w @ np.exp(v[panel,2] / .022)) + .013
    s = (smooth(.187, .095, np.abs(cage[panel,0]))*smooth(.048,.098,v[panel,2])
         * smooth(1.046,1.17,y[panel])*smooth(1.48,1.4,y[panel]))
    p[panel,2] += .86*s*(envelope-front[:,2])
    # Distribute the cloth allowance across the shoulder and underarm joins.
    jacket = torso * (1.-arm) * smooth(.77,1.11,y)*smooth(1.51,1.388,y)
    for _ in range(4):
        p += (.39*jacket)[:,None] * (adj@p-p)
    p[:, 1] = np.maximum(p[:, 1], 0.)
    return p, fitted


def eye_mesh(center, radius):
    # Parametric sclera, iris and pupil in neutral clay. Angles start on +Z.
    r = float(radius)
    a = np.array([.0001, .135, .15, .17, .32, .405, .43, .46, .49, .52, .57, .63])
    a = np.r_[a, np.linspace(.69, np.pi - .0001, 28)]
    b = np.arange(64) * (np.pi / 32)
    u, w = np.meshgrid(a, b, indexing="ij")
    n = np.stack([np.sin(u) * np.cos(w), np.sin(u) * np.sin(w), np.cos(u)], -1)
    shade = np.interp(u, [0, .15, .17, .32, .43, .46, .49, .52, 2.],
                      [.014, .014, .068, .10, .055, .034, .23, .53, .51])
    shade += .51 * np.exp(-((n[..., 0]+.12)**2 + (n[..., 1]-.13)**2)/.003)
    ids = np.arange(u.size).reshape(u.shape)
    rolled = np.roll(ids, -1, axis=1)
    faces = np.stack([ids[:-1], ids[1:], rolled[1:], rolled[:-1]], -1).reshape(-1, 4)
    n = n.reshape(-1, 3)
    return center + n*r, n, shade.reshape(-1, 1)*np.array([1., .99, .96]), faces


def split(data, faces, uv):
    ids, lookup = np.unique(np.column_stack([faces.ravel(), uv.reshape(-1, 2)]),
                            axis=0, return_inverse=True)
    render = data[ids[:, 0].astype(int)]
    q = lookup.reshape(-1, 4)
    return render, ids[:, 1:], q[:, [0, 1, 2, 0, 2, 3]].reshape(-1, 3)


def make_surface(ctrl, mouth, neck_w, eyes, radii, lip_loop, eye_loop):
    cage, f, uv, joint, weight = hm08()
    arm = np.sum(weight * (((joint >= 6) & (joint <= 10))
                          | ((joint >= 17) & (joint <= 21)) | (joint >= 30)), axis=1)
    p, col = dressed(ctrl, cage, f, arm)
    # Avoid a color discontinuity at the eyelid/eye and inner lip contacts.
    from scipy.sparse.csgraph import connected_components
    adj = neighbours(f, len(cage)).tocoo()
    rim = np.isin(np.arange(len(cage)), np.asarray(lip_loop, int))
    inside = ~(rim[adj.row] | rim[adj.col])
    _, labels = connected_components(coo_matrix(
        (adj.data[inside], (adj.row[inside],adj.col[inside])), shape=adj.shape))
    oral = labels == labels[537]
    if not 1 < oral.sum() < 750:
        raise ValueError("Oral boundary is not a loop")
    col[oral] *= .035
    col[rim] *= .12
    col[np.asarray(eye_loop, int).ravel()] *= .55
    data = np.column_stack([p, p + mouth - ctrl, col, neck_w, cage, arm])
    data, quads, tex = refine(data, f, uv)
    a, b = data[:, :3], data[:, 3:6]
    # Garment color and relief follow the same edges in both poses.
    local = data[:,10:13]
    # Clip the neckline and waistband in rest coordinates for a sharp fabric edge.
    y = local[:,1]
    top = smooth(.912,.931,y)
    wrist = smooth(.711,.730,np.abs(local[:,0]))*data[:,13]
    radius = np.hypot(local[:,0], .97*(local[:,2]-.007))
    border = np.maximum.reduce([np.minimum(1.51-y,radius-.072),1.435-y,np.abs(local[:,0])-.108])
    exposed = np.maximum(smooth(.007,-.006,border), wrist)
    region = (y < 1.525)&(wrist<1.)
    shade = mix(np.array([[.072, .095, .118]]), np.array([[.17, .217, .25]]), top)
    cuff = smooth(.027,.012,np.minimum(np.abs(y-.918),np.abs(np.abs(local[:,0])-.699)))
    collar = smooth(.018,.006,np.abs(border-.009))*smooth(.119,.097,np.abs(local[:,0]))
    band = np.maximum(cuff,collar)
    shade = mix(shade, np.array([.039,.065,.081]), band)
    body_rgb = mix(shade, np.array([.50,.475,.44]), exposed)
    data[region,6:9] = body_rgb[region]
    offset = (.0015*band)[:,None]*normals(a, quads)
    a = a + offset
    b = b + offset
    n, m = normals(a, quads), normals(b, quads)
    # Curvature occlusion is evaluated once in bind pose on the unified surface.
    adj = neighbours(quads, len(a))
    h = ((adj @ a - a) * n).sum(1)
    ao = 1. - .32 * np.clip(h / .00078, 0, 1)
    # Multi-radius concavity shading. No skin textures or hair in this probe.
    lap = a
    for _ in range(8):
        lap = adj @ lap
    shadow = np.clip(((lap-a)*n).sum(axis=1)/.0028,0,1)
    ao *= 1. - .45*shadow*smooth(1.527,1.58,y)
    # Suppress window highlights inside the nares and on the oral boundary.
    nostril = np.exp(-((np.abs(local[:,0])-.010)/.0055)**2 - ((y-1.620)/.0046)**2)
    ao *= 1. - .60*nostril*smooth(.073,.082,local[:,2])
    colors = data[:, 6:9] * ao[:, None]
    rows, tex, tri = split(np.column_stack([a, n, b, m, colors, data[:, 9]]), quads, tex)
    for center, radius in zip(eyes, radii):
        sphere, norm, color, ef = eye_mesh(center, radius)
        tri = np.vstack([tri, len(rows) + ef[:, [0, 1, 2, 0, 2, 3]].reshape(-1, 3)])
        rows = np.vstack([rows, np.column_stack(
            [sphere, norm, sphere, norm, color, np.ones(len(sphere))])])
        tex = np.vstack([tex, (norm[:, :2]+1)*.5])
    return (rows[:, :3], rows[:, 3:6], rows[:, 6:9], rows[:, 9:12],
            rows[:, 12:15], tex, rows[:, 15].clip(0, 1), tri)

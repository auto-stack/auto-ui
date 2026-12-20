"""Coarsen registered V8/V9 GLBs without modifying their rig, textures or clips.

The adaptive cuts are reversible because V8 keeps every V7 row in place.
Triangle connectivity comes from V7, all surface data from the new model.
Keep the V8 tear line and lashes as separate geometry. V9 support vertices
after that segment are high-LOD only. Choose the resulting GLB at load time.
"""
from argparse import ArgumentParser
from copy import deepcopy
from hashlib import sha256
from pathlib import Path

import numpy as np

from bake import WORK
from face_v6_views import KEYS, pair
from face_v8_base import Head
from face_v8_contacts import TARGETS, regions, track, evaluate
from face_v8_topology import Grid, edge_audit
from mv_measure import read_json
from nose_v5_mesh import channel, parse, repack
from verify import require


def primitive(doc):
    mesh, = doc["meshes"]
    prim, = mesh["primitives"]
    require(mesh["extras"]["targetNames"] == TARGETS and len(prim["targets"]) == 4,
            "Need V8 expression order")
    return prim


def contacts(blob, m):
    doc, buf = parse(blob)
    prim = primitive(doc)
    def mm(t):
        return channel(doc, buf, t["POSITION"]).astype(float)*1000.
    p = mm(prim["attributes"]) - m.origin
    f = channel(doc, buf, prim["indices"]).reshape(-1, 3)
    motion = np.stack([mm(t) for t in prim["targets"]])
    tr = track(doc, buf, 4)
    times = np.sort(np.r_[tr[0], .5*(tr[0][1:]+tr[0][:-1])])
    evidence = {}
    for region, tags in regions(m, None):
        data = evaluate((p, motion, f, tr), region, tags, times)
        poses = data['poses']
        evidence[region] = dict(poses=len(poses),
            skin_crossings=max(r['counts']['skin_skin'] for r in poses),
            skin_flips=max(r['flips']['skin'] for r in poses),
            total_crossings=max(r['total'] for r in poses),
            degenerate=max(r['degenerate'] for r in poses))
    return evidence


def lod(blob, key, review, check=True):
    actor, src = pair(review, key)
    reference = (pair(review, key, True)[1]/(key+'.glb')).read_bytes()
    recorded = read_json(review/'shape.json')[key]
    require(sha256(reference).hexdigest() == recorded["glb_sha256"], "V8 reference drift")
    m = Head(src/(key+'.glb'), actor)
    grid = Grid(m)
    base_doc, base_buf = parse(reference)
    base = primitive(base_doc)
    doc, buf = parse(blob)
    prim = primitive(doc)
    read = lambda i: channel(doc, buf, i)
    prior = lambda i: channel(base_doc, base_buf, i)
    attr = prim["attributes"]
    v = len(read(attr["POSITION"]))
    f = read(prim["indices"]).reshape(-1, 3)
    n = len(m.p)
    split = n + len(grid.edges)
    end = len(prior(base["attributes"]["POSITION"]))
    require(v >= end > split and doc["nodes"] == base_doc["nodes"] and
            doc["skins"] == base_doc["skins"], "Actor or rig mismatch")
    ref_faces = prior(base["indices"]).reshape(-1, 3)
    ribbons = ref_faces[len(grid.faces):]
    require(np.array_equal(ref_faces[:len(grid.faces)], grid.faces) and
            ribbons.min() == split and ribbons.max() == end-1, "Unregistered V8 mesh")
    # New rings may subdivide a V8 triangle. Require exact shared UV/skin
    # addresses for the inherited part and unchanged eyelash connectivity.
    for name in ("JOINTS_0", "WEIGHTS_0", "TEXCOORD_0"):
        require(np.array_equal(read(attr[name])[:end], prior(base["attributes"][name])),
                "Unregistered "+name+" row order")
    require(np.array_equal(f[((f >= split) & (f < end)).all(1)], ribbons),
            "Changed accessory layout")
    if v == end:
        require(np.array_equal(f, ref_faces), "Unexpected V8 surface")
    rows = np.r_[0:n, split:end]
    tris = np.vstack([m.f, ribbons.astype(int)-split+n]).astype("<u4")
    streams = {prim["indices"]:tris.reshape(-1, 1)}
    keys = [*attr.values(), *(a for t in prim["targets"] for a in t.values())]
    for i in keys:
        data = read(i)
        require(len(data) == v and np.isfinite(data).all(), "Invalid vertex stream")
        streams[i] = data[rows]
    doc["asset"]["copyright"] += " AGE Face V9: reduced to V7 surface with inherited V8 eye details."
    reduced = repack(deepcopy(doc), buf, streams)
    low_doc, low_buf = parse(reduced)
    for i, expected in streams.items():
        require(channel(low_doc, low_buf, i).tobytes() == expected.tobytes(), "LOD changed row")
    # Reconstruction deviation at removed adaptive edge samples. These
    # samples are identical to V8's construction sites for all V9 variants.
    a, b = grid.edges.T
    def error(x):
        deviation = (x[n:split] - .5*(x[a]+x[b]))*1000.
        norms = np.linalg.norm(deviation, axis=1)
        return dict(mean=float(norms.mean()), p95=float(np.quantile(norms, .95)), max=float(norms.max()))
    p = read(attr['POSITION']).astype(float)
    errors = dict(neutral=error(p))
    _, remap = np.unique(p[:n], axis=0, return_inverse=True)
    audit = edge_audit(remap.ravel()[m.f])
    require(audit == recorded["old"], "Coarse skin has a seam or a winding issue")
    for name, t in zip(TARGETS, prim["targets"]):
        errors[name] = error(p + read(t["POSITION"]))
    meta = dict(full_vertices=v, full_triangles=len(f), vertices=len(rows), triangles=len(tris),
                retained_exact=True, removed_adaptive=len(a), removed_extra=v-end, surface=audit,
                adaptive_midpoint_deviation_mm=errors)
    if check:
        meta['contacts'] = contacts(reduced, m)
        require(all(not c['skin_crossings'] and not c['skin_flips'] and not c['degenerate']
                    for c in meta['contacts'].values()) and
                not meta['contacts']['oral']['total_crossings'], "LOD contact regression")
    return reduced, meta


if __name__ == '__main__':
    cli = ArgumentParser(description=__doc__)
    cli.add_argument("source", type=Path)
    cli.add_argument("target", type=Path)
    cli.add_argument("--key", choices=KEYS, required=True)
    cli.add_argument("--review", type=Path, default=WORK/"face-v8-review")
    args = cli.parse_args()
    out, stats = lod(args.source.read_bytes(), args.key, args.review)
    print(stats)
    with args.target.open("xb") as fp:
        fp.write(out)

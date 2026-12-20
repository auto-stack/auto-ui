"""Isolated AGE preview of two published scan surfaces in the V6 light rig.

Use only source triangles in a common crop, without skinning, surface fitting,
smoothing, hole filling, texture, decimation or retopology. No model input or
preview output is copied to a game package.
"""
from argparse import ArgumentParser
from hashlib import sha256
import json
from pathlib import Path
import shutil
import struct

import numpy as np

from bake import WORK, atom, call, shot, write_json
from face_v6_scan import load_dense_scans, load_fisher_scans


ROOT = WORK/"face-v6-scans"
EXE = WORK/"nose-v4-work"/"age-asset.exe"
STAGE = WORK/"face-v6-final"/"before"
# Keep the central face at native density within AGE's 3M-index static GLB budget.
# The +X cheek extends past the front framing so the profile shows its surface.
CROP = np.array([[-51., -53., -85.], [79., 53., 1.]])
FRAMES = [("front", 0), ("oblique", 45), ("profile", 90)]


def crop_geometry(p, f):
    inside = np.all((p >= CROP[0]) & (p <= CROP[1]), axis=1)
    kept = f[inside[f].all(axis=1)]
    if kept.size > 3_000_000:
        raise ValueError("V6 crop exceeds AGE static GLB index budget")
    indexing = np.zeros(len(p), dtype=bool)
    indexing[kept.ravel()] = True
    remap = np.cumsum(indexing, dtype=np.int32)-1
    v = p[indexing]
    tri = remap[kept]
    if len(tri) == 0 or not np.array_equal(v[tri[:10]], p[kept[:10]]):
        raise ValueError("Invalid V6 preview crop")
    # Area-weighted normals on this exact crop, with no coordinate filtering.
    normals = np.zeros_like(v)
    for start in range(0, len(tri), 100000):
        section = tri[start:start+100000]
        a, b, c = v[section.T]
        n = np.cross(b-a, c-a)
        for indices in section.T:
            np.add.at(normals, indices, n)
    length = np.linalg.norm(normals, axis=1)
    # A few isolated edge fragments have perfectly opposing area sums.
    # Reuse their first incident triangle normal without changing topology.
    if np.any(length == 0):
        zero = np.flatnonzero(length == 0)
        first = np.full(len(v), len(tri), dtype=np.int32)
        rows = np.arange(len(tri), dtype=np.int32)
        for indices in tri.T:
            np.minimum.at(first, indices, rows)
        a, b, c = v[tri[first[zero]].T]
        normals[zero] = np.cross(b-a, c-a)
        length[zero] = np.linalg.norm(normals[zero], axis=1)
        if not np.all(length > 0):
            raise ValueError("Invalid normal on V6 scan")
    return (v*.001).astype("<f4"), (normals/length[:, None]).astype("<f4"), tri.astype("<u4")


def emit_static(file, p, n, f, meta):
    """Single-primitive static glTF in metres, tip at the origin."""
    views, accessors = [], []
    offset = 0
    for values, component, kind, target in ((p, 5126, "VEC3", 34962),
                                             (n, 5126, "VEC3", 34962),
                                             (f.ravel(), 5125, "SCALAR", 34963)):
        views.append(dict(buffer=0, byteOffset=offset, byteLength=values.nbytes, target=target))
        accessors.append(dict(bufferView=len(views)-1, componentType=component,
                              count=len(values), type=kind))
        offset += values.nbytes
    accessors[0].update(min=p.min(axis=0).tolist(), max=p.max(axis=0).tolist())
    notice = (f'{meta["title"]} by {meta["credit"]}. {meta["source"]}. '
              f'{meta["license"]} {meta["license_url"]}. Changes include a rigid turn, '
              'exact seam merge, common face crop, recomputed normals, grey clay and scale '
              'conversion. The original scanner units are assumed to be mm.')
    primitive = dict(attributes=dict(POSITION=0, NORMAL=1), indices=2, material=0, mode=4)
    material = dict(name="clay", pbrMetallicRoughness=dict(
                    baseColorFactor=[.52, .495, .46, 1.], roughnessFactor=.48, metallicFactor=0.))
    doc = dict(asset=dict(version="2.0", generator="AGE V6 scanner inspection", copyright=notice),
               scene=0, scenes=[dict(nodes=[0])], nodes=[dict(name=meta["id"], mesh=0)],
               meshes=[dict(name=meta["id"], primitives=[primitive])], materials=[material],
               accessors=accessors, bufferViews=views, buffers=[dict(byteLength=offset)])
    header = json.dumps(doc, ensure_ascii=True, allow_nan=False).encode("ascii")
    header += b" "*(-len(header) % 4)
    with file.open("xb") as out:
        out.write(struct.pack("<4sIII4s", b"glTF", 2, 28+len(header)+offset, len(header), b"JSON"))
        out.write(header)
        out.write(struct.pack("<I4s", offset, b"BIN\0"))
        for values in (p, n, f):
            out.write(values.tobytes())
    return notice


def scene(stage, key):
    original = json.loads((stage/"m1.json").read_text(encoding="utf8"))
    target = np.array([0., 1.575, .137])
    frames = [dict(shot(name, az, 0, target, .534, original["shots"][0]["fov"]),
                   subjects=[key]) for name, az in FRAMES]
    actor = dict(id=key, asset=dict(source=key+".glb"), position=[0., 1.575, .161])
    return dict(version=1, width=original["width"], height=original["height"], environment=original["environment"],
                entities=[original["entities"][0], actor], shots=frames)


def render(root, out, stage, exe, reader):
    (key, (p, f, meta)), = reader(root).items()
    points, normals, triangles = crop_geometry(p, f)
    del p, f
    model = out/(key+".glb")
    notice = emit_static(model, points, normals, triangles, meta)
    atom(exe, out, key, scene(stage, key))
    recipe = key+".age3d.at"
    call(exe, out, "validate", recipe)
    report = call(exe, out, "check", recipe, out/key, "--ssaa", 2)
    if (not report["passed"] or [s["name"] for s in report["shots"]] != [a for a, _ in FRAMES]
            or any(s["subjects"].get(key, 0) <= 0 for s in report["shots"])):
        raise ValueError("Incomplete AGE scanner inspection for "+key)
    print(key, len(points), len(triangles), report["backend"], report["adapter"], flush=True)
    return key, dict(credit=notice, source=meta, vertices=len(points), triangles=len(triangles),
                     glb_sha256=sha256(model.read_bytes()).hexdigest(), crop_mm=CROP.tolist(),
                     report=key+"/report.json", frames={name: sha256((out/key/(name+".png")).read_bytes()).hexdigest()
                                                       for name, _ in FRAMES})


def main():
    cli = ArgumentParser(description=__doc__)
    cli.add_argument("--root", type=Path, default=ROOT)
    cli.add_argument("--stage", type=Path, default=STAGE)
    cli.add_argument("--exe", type=Path, default=EXE)
    cli.add_argument("--out", type=Path, default=ROOT/"preview")
    args = cli.parse_args()
    out = args.out.resolve()
    out.mkdir(parents=True, exist_ok=True)
    stage = out/"stage.age3d.at"
    if not stage.exists():
        shutil.copyfile(args.stage/"stage.age3d.at", stage)
    if stage.read_bytes() != (args.stage/"stage.age3d.at").read_bytes():
        raise ValueError("Stage differs from the frozen V6 input")
    manifest = dict(render(args.root, out, args.stage, args.exe.resolve(), reader)
                    for reader in (load_dense_scans, load_fisher_scans))
    write_json(out/"sources.json", manifest)
    (out/"CREDITS.md").write_text("# Scan attribution\n\n"+"\n\n".join(
        entry["credit"] for entry in manifest.values())+"\n", encoding="utf8")


if __name__ == "__main__":
    main()

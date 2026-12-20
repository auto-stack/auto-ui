"""Independent V6 facial geometry. Two deliberately separate input groups.

The Thunk3D scanner surface is high density. HUTUBS acoustic head meshes have
much lower density. Preserve the published surfaces, including both cheeks and
upper lip. No symmetry fit, ICP, resampling, identity normalization, training
or tuning. Neither group is sensor data or sub-millimetric ground truth.
"""
from argparse import ArgumentParser
from hashlib import sha256
from io import BytesIO
import json
from pathlib import Path
import struct

import numpy as np


OBJAVERSE = "https://huggingface.co/datasets/allenai/objaverse/resolve/main/"
THUNK_ID = "thunk3d_3de736fe"
FISHER_ID = "thunk3d_b55743f9"
SCANS = {
    THUNK_ID: dict(filename="thunk-face.glb", block="094", published="2020-10-16",
                   uid="3de736fe654e43fb8702d958dff95670", slug="human-face",
                   digest="173ddaba8ae4f3df9739f1427dc5bec1e96a0173309b087fb79a06f0500f392c",
                   excerpt="Human Face Scanned by Thunk3D Handheld Scanner",
                   vertices=2578356, triangles=3963120, welded=1991726, tip=900914,
                   right=[1., .025, .13], up=[0., 1., -.35]),
    FISHER_ID: dict(filename="fisher-face.glb", block="067", published="2018-12-12",
                    uid="b55743f9347e4517b2286f6fb07e4617", slug="face",
                    digest="f2c76f95e5faeabf98b144cc0798411166d4f1b8ee6a477f248481220ace80c4",
                    excerpt="Scan Face by Thunk3D Fisher 3D scanner !",
                    vertices=362157, triangles=605316, welded=304326, tip=76157,
                    right=[1., -.02, .62], up=[0., 1., -.10]),
}
SOURCE = "https://www.sofaconventions.org/data/database/hutubs/"
CREDIT = ("Fabian Brinkmann, Manoj Dinakaran, Robert Pelzer, Peter Grosche, Daniel Voss, "
          "Stefan Weinzierl (2019). A Cross-validated database of measured and simulated "
          "HRTFs including 3D head meshes and anthropometric features. J. Audio Eng. Soc.")
# First four distinct human subjects with published meshes. PP1 is a simulator.
HUTUBS = {
    2: (198732, 397460, "05c72f86a86851c64a6ff7bf77f83d87abd26ac050f7b033de10063cbd8e1dee"),
    3: (113749, 227494, "4d0597e9140e0a550f8cd7b739247eee4860afc7c12321730b85a8a7f9870697"),
    4: (135378, 270752, "7b732371743f94b0b784160cc053ba852313a48d821408f3a836c950133e9e0e"),
    5: (144177, 288350, "bffd8c8b50532186f1278c18fd9935d2e2bb785aa356a58b84cd799fdba15ec9"),
}


def _density(p, f):
    """Median length of unique edges entirely within the stated nose box."""
    inside = (np.abs(p[:, 0]) <= 34) & (np.abs(p[:, 1]) <= 35) & (p[:, 2] >= -45)
    faces = f[inside[f].all(axis=1)]
    if not len(faces):
        raise ValueError("Missing midface surface")
    edges = np.concatenate([faces[:, [0, 1]], faces[:, [1, 2]], faces[:, [2, 0]]])
    a, b = np.unique(np.sort(edges, axis=1), axis=0).T
    return {"box_mm": [[-34, -35, -45], [34, 35, 0]], "vertices": int(inside.sum()),
            "triangles": len(faces), "edges": len(a),
            "median_edge_mm": float(np.median(np.linalg.norm(p[a]-p[b], axis=1)))}


def _read_hutubs(file: Path, subject: int):
    nv, nf, digest = HUTUBS[subject]
    raw = file.read_bytes()
    if sha256(raw).hexdigest() != digest:
        raise ValueError("HUTUBS digest mismatch: "+file.name)
    header, sep, body = raw.partition(b"end_header\n")
    if (not sep or not header.startswith(b"ply\nformat ascii 1.0\n")
            or f"element vertex {nv}\n".encode() not in header
            or f"element face {nf}\n".encode() not in header):
        raise ValueError("Unexpected HUTUBS PLY layout")
    stream = BytesIO(body)
    # Source +X forward, +Y left, +Z up. Cyclic rotation preserves winding.
    p = np.loadtxt(stream, max_rows=nv, usecols=(1, 2, 0))*1000.
    faces = np.loadtxt(stream, dtype=np.int64)
    if (p.shape != (nv, 3) or faces.shape != (nf, 4) or not np.isfinite(p).all()
            or not np.all(faces[:, 0] == 3)):
        raise ValueError("Invalid HUTUBS surface")
    f = faces[:, 1:].copy()
    if f.min() < 0 or f.max() >= nv:
        raise ValueError("PLY index outside vertex table")
    tip = int(np.argmax(p[:, 2]))
    origin = p[tip].copy()
    p -= origin
    meta = {
        "id": f"hutubs_pp{subject}", "source": SOURCE+file.name,
        "source_type": "processed HUTUBS acoustic head mesh", "credit": CREDIT,
        "doi": "https://doi.org/10.14279/depositonce-8487",
        "license": "CC BY 4.0", "license_url": "https://creativecommons.org/licenses/by/4.0/",
        "documentation": SOURCE+"Documentation.pdf", "sha256": digest,
        "usage": "independent cross-check only", "raw_sensor_data": False,
        "source_vertices": nv, "source_faces": nf, "units": "mm",
        "tip_index": tip, "origin_mm": origin.tolist(),
        "processing": "xyz_mm = 1000 * ply_xyz[:, [1, 2, 0]] - origin_mm, discard RGB only",
        "nose_density": _density(p, f),
    }
    return p, f, meta


def load_scans(path: Path):
    """Return full head surfaces in mm (+Y up, +Z forward, nose tip at zero)."""
    samples = {}
    for subject in HUTUBS:
        sample = _read_hutubs(Path(path)/f"pp{subject}_3DheadMesh.ply", subject)
        samples[sample[2]["id"]] = sample
    return samples


def _read_thunk(raw, key=THUNK_ID):
    """Decode ONLY the hash-pinned position, normal and triangle buffers."""
    spec = SCANS[key]
    if sha256(raw).hexdigest() != spec["digest"]:
        raise ValueError("Thunk3D digest mismatch")
    magic, version, size, length, kind = struct.unpack_from("<4sIII4s", raw)
    if (magic, version, size, kind) != (b"glTF", 2, len(raw), b"JSON"):
        raise ValueError("Invalid GLB header")
    doc = json.loads(raw[20:20+length])
    start = 28+length
    if struct.unpack_from("<I4s", raw, start-8) != (len(raw)-start, b"BIN\0"):
        raise ValueError("Missing GLB buffer")
    credit = doc["asset"]["extras"]
    expected = "https://sketchfab.com/3d-models/"+spec["slug"]+"-"+spec["uid"]
    if credit["source"] != expected or not credit["license"].startswith("CC-BY-4.0 "):
        raise ValueError("Unexpected scan source or license")

    def rows(i, position=True):
        a = doc["accessors"][i]
        v = doc["bufferViews"][a["bufferView"]]
        c, kind, cols, dtype = ((5126, "VEC3", 3, "<f4") if position
                                else (5125, "SCALAR", 1, "<u4"))
        if (a["componentType"] != c or a["type"] != kind or v["buffer"] != 0
                or v.get("byteStride", 4*cols) != 4*cols):
            raise ValueError("Unexpected packed GLB accessor")
        offset = start+v.get("byteOffset", 0)+a.get("byteOffset", 0)
        return np.frombuffer(raw, dtype=dtype, offset=offset, count=cols*a["count"])

    nodes = doc["nodes"]
    transform = np.array(nodes[0]["matrix"]).reshape(4, 4)
    p = np.empty((spec["vertices"], 3), dtype="<f4")
    f = np.empty((spec["triangles"], 3), dtype=np.int32)
    n = m = 0
    for node in nodes[1]["children"]:
        prim, = doc["meshes"][nodes[node]["mesh"]]["primitives"]
        attrib = prim["attributes"]
        points = rows(attrib["POSITION"]).reshape(-1, 3)
        normals = rows(attrib["NORMAL"]).reshape(-1, 3)
        faces = rows(prim["indices"], False).reshape(-1, 3)
        if prim["mode"] != 4 or faces.max() >= len(points):
            raise ValueError("Invalid GLB triangle list")
        _check_winding(points, faces, normals)
        p[n:n+len(points)] = points
        f[m:m+len(faces)] = faces+n
        n += len(points)
        m += len(faces)
    if n != len(p) or m != len(f) or not np.isfinite(p).all():
        raise ValueError("Incomplete Thunk3D surface")
    return p, f, transform, credit


def _check_winding(points, faces, normals):
    # Check against local supplied normals, not global Z. Nostrils turn away.
    a, b, c = points[faces.T].astype(np.float64)
    dot = (np.cross(b-a, c-a)*normals[faces].sum(axis=1)).sum(axis=1)
    if not np.all(dot > 0):
        raise ValueError("Reversed or degenerate scan triangle")


def _weld_exact(p, f):
    """Join bit-identical GLB partition seams. No radius-based correspondence."""
    keys = np.ascontiguousarray(p).view(np.dtype((np.void, p.itemsize*3))).ravel()
    _, keep, remap = np.unique(keys, return_index=True, return_inverse=True)
    # Restore first-occurrence order so indexing does not depend on float sort.
    order = np.argsort(keep)
    indices = np.empty(len(keep), dtype=np.int32)
    indices[order] = np.arange(len(order))
    return p[keep[order]], indices[remap.ravel()][f]


def _frame(key=THUNK_ID):
    """Fixed initial orientation from the ear line and visual head pitch."""
    x = np.array(SCANS[key]["right"])
    x /= np.linalg.norm(x)
    z = np.cross(x, SCANS[key]["up"])
    z /= np.linalg.norm(z)
    return np.array([x, np.cross(z, x), z])


def load_dense_scans(path: Path):
    """High-density published scanner surface. Units are nominal, not calibrated."""
    return _load_dense(path, THUNK_ID)


def load_fisher_scans(path: Path):
    """Second, separately selected Fisher scan, excluded from the primary set."""
    return _load_dense(path, FISHER_ID)


def _load_dense(path: Path, key):
    spec = SCANS[key]
    raw = (Path(path)/spec["filename"]).read_bytes()
    source, tri, transform, credit = _read_thunk(raw, key)
    del raw
    xyz, f = _weld_exact(source, tri)
    if len(xyz) != spec["welded"]:
        raise ValueError("Unexpected split-vertex count")
    frame = _frame(key)
    axis = transform[:3, :3] @ frame.T
    if not np.isclose(np.linalg.det(axis), 1., atol=1e-6):
        raise ValueError("The scan frame changed handedness or scale")
    # The pinned vertex is the forward-most point, on the tip of the nose.
    tip = source[spec["tip"]].astype(np.float64)
    p = (xyz.astype(np.float64)-tip) @ axis
    if p[:, 2].max() > 1e-8:
        raise ValueError("Unexpected scan nose origin")
    origin = tip @ transform[:3, :3]+transform[3, :3]
    meta = {
        "id": key, "source": credit["source"], "credit": credit["author"],
        "title": credit["title"], "source_type": "published handheld scanner surface",
        "description_excerpt": spec["excerpt"], "published": spec["published"],
        "archive": OBJAVERSE+"glbs/000-"+spec["block"]+"/"+spec["uid"]+".glb",
        "catalog": OBJAVERSE+"metadata/000-"+spec["block"]+".json.gz",
        "license": "CC BY 4.0", "license_url": "https://creativecommons.org/licenses/by/4.0/",
        "sha256": spec["digest"], "usage": "independent validation only", "raw_sensor_data": False,
        "units": "nominal mm", "calibrated": False, "mm_per_model_unit": 1.,
        "source_vertices": len(source), "source_faces": len(tri),
        "vertices": len(p), "faces": len(f), "winding_matches_supplied_normals": True,
        "tip_source_index": spec["tip"], "origin_mm": origin.tolist(), "frame": frame.tolist(),
        "processing": ("Merge bit-identical GLB positions only. Keep every triangle in source "
                       "order. xyz = (scene_xyz - origin_mm) @ frame.T. No size normalization."),
        "nose_density": _density(p, f),
    }
    return {key: (p, f, meta)}


if __name__ == "__main__":
    parser = ArgumentParser(description=__doc__)
    parser.add_argument("path", type=Path)
    choice = parser.add_mutually_exclusive_group()
    choice.add_argument("--dense", action="store_true")
    choice.add_argument("--fisher", action="store_true")
    args = parser.parse_args()
    reader = load_fisher_scans if args.fisher else load_dense_scans if args.dense else load_scans
    print(json.dumps({k: m for k, (_, _, m) in reader(args.path).items()},
                     indent=2, allow_nan=False))

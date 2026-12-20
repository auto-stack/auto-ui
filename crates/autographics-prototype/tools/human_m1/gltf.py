"""Export one welded, skinned M1 inspection mesh to the AGE glTF 2.0 path."""
import json
import struct

import numpy as np


def emit(path, subject, surface, pivot, attribution, extras=()):
    """Export a torso reference, neck turn, jaw and optional expression and gaze."""
    data, views, accessors = bytearray(), [], []

    def add(arr, kind, bounds=False):
        a = np.ascontiguousarray(arr)
        if not np.isfinite(a).all():
            raise ValueError("Non-finite mesh attribute")
        component = {"<f4": 5126, "|u1": 5121, "<u4": 5125}[a.dtype.str]
        data.extend(b"\x00" * (-len(data) % 4))
        views.append(dict(buffer=0, byteOffset=len(data), byteLength=a.nbytes))
        data.extend(a.tobytes())
        info = dict(bufferView=len(views) - 1, type=kind, count=len(a),
                    componentType=component)
        if bounds:
            info.update(min=a.min(axis=0).reshape(-1).tolist(),
                        max=a.max(axis=0).reshape(-1).tolist())
        accessors.append(info)
        return len(accessors) - 1

    def vec(a):
        return add(np.asarray(a, "<f4"), "VEC3")

    p, normals, opened, open_normals, colors, uv, influence, triangles = surface
    count = len(p)
    if not (count == len(uv) == len(influence) == len(colors)
            and triangles.min() == 0 and triangles.max() < count):
        raise ValueError("Invalid M1 surface arrays")
    joints = np.zeros((count, 4), "u1")
    joints[:, 1] = 1
    weights = np.zeros((count, 4), "<f4")
    weights[:, 1] = influence
    weights[:, 0] = 1.0 - weights[:, 1]
    if weights.min() < 0 or weights.max() > 1:
        raise ValueError("Invalid skin weights")
    attr = dict(POSITION=add(p.astype("<f4"), "VEC3", True), NORMAL=vec(normals),
                TEXCOORD_0=add(uv.astype("<f4"), "VEC2"), COLOR_0=vec(colors),
                JOINTS_0=add(joints, "VEC4"), WEIGHTS_0=add(weights, "VEC4"))
    targets = [dict(POSITION=add((g - p).astype("<f4"), "VEC3", True),
                    NORMAL=vec(ns - normals)) for g,ns in [(opened,open_normals),*extras]]
    names = ["jaw_open","expression_01","gaze"][:len(targets)]
    primitive = dict(attributes=attr, material=0, targets=targets,
                     indices=add(triangles.astype("<u4").ravel(), "SCALAR"))
    mesh = dict(name=subject, primitives=[primitive], weights=[0.0]*len(targets),
                extras=dict(targetNames=names))
    # Matrices in the glTF buffer are column-major.
    inv = np.tile(np.eye(4, dtype="<f4"), (2, 1, 1))
    inv[1, 3, :3] = -pivot
    skin = dict(name="M1_neck_test", joints=[1, 2], skeleton=1,
                inverseBindMatrices=add(inv, "MAT4"))
    nodes = [dict(name=subject, mesh=0, skin=0),
             dict(name="chest", children=[2]),
             dict(name="head", translation=pivot.tolist())]
    time = add(np.array([0, .6, 1.2, 1.8, 2.4, 3., 3.6, 4.2, 4.8], "<f4"), "SCALAR", True)
    # Hold the first and last neutral key. Two isolated controls and a combination.
    angle = np.radians(np.array([0., 30., 30., 0., 0., 0., 0., 0., 0.])) / 2
    rotations = np.stack((angle * 0, np.sin(angle), angle * 0, np.cos(angle)), axis=1)
    rot = add(rotations.astype("<f4"), "VEC4")
    keys = np.zeros((9,3), "<f4")
    keys[2:4,0] = keys[5,1] = keys[7,2] = 1.
    jaw = add(keys[:,:len(targets)].ravel(), "SCALAR")
    animation = dict(name="probe",
                     samplers=[dict(input=time, output=rot), dict(input=time, output=jaw)],
                     channels=[dict(sampler=0, target=dict(node=2, path="rotation")),
                               dict(sampler=1, target=dict(node=0, path="weights"))])
    doc = dict(asset=dict(version="2.0", generator="AGE Human M1", copyright=attribution),
               scene=0, scenes=[dict(nodes=[0, 1])], nodes=nodes, meshes=[mesh],
               skins=[skin], animations=[animation],
               materials=[dict(name="clay", pbrMetallicRoughness=dict(
                   metallicFactor=0., roughnessFactor=.78))],
               accessors=accessors, bufferViews=views, buffers=[dict(byteLength=len(data))])
    encoded = json.dumps(doc, ensure_ascii=True, separators=(",", ":"),
                         allow_nan=False).encode("ascii")
    encoded += b" " * (-len(encoded) % 4)
    with path.open("xb") as out:
        out.write(struct.pack("<4sIIII", b"glTF", 2, 28 + len(encoded) + len(data),
                              len(encoded), 0x4E4F534A))
        out.write(encoded)
        out.write(struct.pack("<II", len(data), 0x004E4942))
        out.write(data)

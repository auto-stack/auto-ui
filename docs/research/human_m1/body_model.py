"""AGE H1.2. Offline adapter and neutral-pose Anny/HMQ1 compatibility checks."""
import contextlib
import hashlib
import io
import json
import os
from pathlib import Path
import runpy
import sys
import tempfile

ROOT = Path(__file__).resolve().parents[3]
HOME = ROOT / "artifacts/age-human-m1"
OUT = HOME / "body"
DEPS = HOME / "deps/anny"
PACKAGE = DEPS / "py"
WHEEL = "anny-0.6.2-py3-none-any.whl"
DIGEST = "bad70bdc2be0dfa9880d60129c3a1339678f08f493184f637dc2825c3e27b8d2"
P4 = ROOT / "artifacts/age-p4/source"
HMQ = ROOT / "crates/autographics-prototype/src/asset3d/human/hm08.hmq"
N, NF = 13380, 13378
LOCAL = ["measure-"+part+"-circ-incr" for part in ("waist", "hips", "thigh", "calf", "upperarm", "underbust")]

os.environ["ANNY_CACHE_DIR"] = str(DEPS / "cache")
os.environ["WARP_CACHE_PATH"] = str(DEPS / "warp")
sys.path.insert(0, str(PACKAGE))
import numpy as np
import torch
import anny


def digest(path):
    with path.open("rb") as stream:
        return hashlib.file_digest(stream, "sha256").hexdigest()


def check(ok, reason):
    if not ok:
        raise ValueError(reason)


def save_report(path, data):
    path.write_text(json.dumps(data, indent=2, allow_nan=False, ensure_ascii=False) + "\n", encoding="utf-8")


def make_model():
    check(digest(DEPS / WHEEL) == DIGEST, "Unexpected Anny wheel")
    check(anny.__version__ == "0.6.2" and Path(anny.__file__).is_relative_to(PACKAGE), "Use the pinned isolated wheel")
    OUT.mkdir(parents=True, exist_ok=True)
    torch.set_num_threads(1)
    model = anny.Anny(rig="makehuman", topology="makehuman", skinning_method="lbs",
                      phenotypes="all", local_changes=LOCAL.copy())
    check(model.template_vertices.device.type == "cpu", "H1.2 expects CPU")
    check(np.array_equal(model.base_mesh_vertex_indices[:N].numpy(), np.arange(N)), "Body order mismatch")
    return model


def yup(v):
    """Anny's Blender metres (X,Y,Z) to AGE metres (X,Z,-Y)."""
    return v[..., [0, 2, 1]] * np.array([1., 1., -1.])


def rebake():
    """Run the existing pinned offline baker unchanged, keeping its joint lookup."""
    with tempfile.TemporaryDirectory(dir=OUT) as directory:
        path = Path(directory) / "neutral.hmq"
        argv = sys.argv
        try:
            sys.argv = ["age-hm08-bake.py", str(P4), str(path)]
            with contextlib.redirect_stdout(io.StringIO()):
                data = runpy.run_path(str(ROOT / "docs/research/age-hm08-bake.py"))
        finally:
            sys.argv = argv
        check(path.read_bytes() == HMQ.read_bytes(), "HMQ1 round-trip mismatch")
    return data


def overlay_weights(model, baked):
    # Map only non-zero body rows. The full source rig also has helper bones.
    idx = model.vertex_bone_indices[:N].numpy()
    w = model.vertex_bone_weights[:N].numpy()
    labels = model.bone_labels
    dense = np.zeros((N, len(baked["names"])))
    for k, label in enumerate(labels):
        ii, jj = np.nonzero((idx == k) & (w > 0))
        if len(ii):
            check(label in baked["mapping"], f"Anny bone {label} has no AGE destination")
            dst = baked["mapping"][label][0]
            np.add.at(dense[:, dst], ii, w[ii, jj])
    check(np.allclose(dense.sum(1), 1., atol=2e-6), "Weights do not sum to one")
    old = np.zeros_like(dense)
    np.put_along_axis(old, baked["keys"], baked["encoded"] / 65535., axis=1)
    l1 = np.abs(old - dense).sum(1)
    loss = 1. - np.sort(dense, axis=1)[:, -4:].sum(1)
    return dict(anny_bones=len(labels), age_slots=len(baked["names"]),
                anny_peak_influences=int((w > 0).sum(1).max()),
                mapped_slots_used=int((dense.sum(0) > 0).sum()),
                normalized_row_max_error=float(np.abs(dense.sum(1) - 1).max()),
                compared_l1_median=float(np.median(l1)), compared_l1_max=float(l1.max()),
                top4_discarded_weight_max=float(loss.max()), top4_nonzero_loss_vertices=int((loss > 1e-6).sum()))


def check_compat(model, baked):
    mpfb = PACKAGE / "anny/data/mpfb2"
    base = mpfb / "3dobjs/base.obj"
    check(digest(base) == digest(P4 / "base.obj"), "MakeHuman source differs")
    raw = yup(model.template_vertices.numpy())
    err = np.linalg.norm(raw - baked["verts"] / 10, axis=1)
    check(err.max() < 1e-7, "Unexpected rest vertices or units")
    faces = model.faces.numpy()[:NF]
    check(np.array_equal(faces, baked["F"]), "Quad correspondence changed")
    corners = model.face_texture_coordinate_indices.numpy()[:NF]
    uv = model.texture_coordinates.numpy()[corners]
    unpacked = (np.rint(baked["uv"].clip(0, 1) * 65535.) / 65535.)[baked["tex"]]
    uv_err = np.abs(unpacked - uv).max()
    check(uv_err < 0.00011, "Unexpected split UV coordinates")
    # Compare the neutral source in the original A-pose; the AGE baker then
    # maps that exact input to the checked-in T-pose with the old weights.
    shifted = yup(model.template_bone_heads.numpy())
    shared, different = [], []
    deltas = {}
    for i, name in enumerate(model.bone_labels):
        if name in baked["sk"]["bones"]:
            delta = np.linalg.norm(shifted[i] - baked["joint"](name) / 10.) * 1000
            deltas[name] = float(delta)
            (shared if delta < .001 else different).append(name)
    check(len(shared)+len(different) > 100, "Insufficient common bone labels")
    bones = dict(joint_label_count=len(deltas), identical_under_1um=len(shared),
                 differences_mm={name: deltas[name] for name in different},
                 source_max_distance_mm=max(deltas.values()))
    report = dict(anny_version=anny.__version__, source="https://pypi.org/project/anny/0.6.2/",
                  wheel_sha256=DIGEST, torch=torch.__version__, numpy=np.__version__,
                  input_sha256={path: digest(mpfb/path) for path in
                                ["3dobjs/base.obj", "rigs/standard/rig.default.json",
                                 "rigs/standard/weights.default.json", "LICENSE.md"]},
                  body_vertices=N, body_quads=NF, body_uv=len(baked["uv"]),
                  all_anny_vertices=len(raw), all_anny_quads=len(model.faces),
                  point_order_match=True, face_order_match=True, max_vertex_error_mm=float(err.max()*1000),
                  max_uv_coordinate_error=float(uv_err), joints=bones,
                  weights=overlay_weights(model, baked), hmq1_rebaked_sha256=digest(HMQ),
                  age_pose="Pinned AGE baker applied to byte-identical MPFB2/HM08 A-pose inputs",
                  age_hmq_readback="byte identical with original AGE weights; new weights audited separately")
    save_report(OUT / "compatibility.json", report)
    return report


if __name__ == "__main__":
    audit = check_compat(make_model(), rebake())
    print("Anny A pose and AGE T pose verified", audit["weights"])

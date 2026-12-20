"""H1.4 Fit explicit adult targets with the pinned Anny CPU model, then remeasure."""
import argparse
import json
from pathlib import Path
import re

from body_model import check, digest, make_model, rebake, save_report, yup, N, NF, OUT, LOCAL
import numpy as np
import torch
from anny.anthropometry import BASE_MESH_WAIST_VERTICES
from anny.shape_distribution import SimpleShapeDistribution
from scipy.optimize import least_squares
from scipy.spatial import ConvexHull

SAMPLE = Path(__file__).with_name("cn-adults.at")
CHANNELS = ["height", "weight", "muscle", "proportions"] + LOCAL
MEASURES = ["height_mm", "mass_kg", "waist_mm", "hip_mm"]
# Internal tolerances for this specific fitted surface. They are not population percentiles.
TOL = np.array([2., 2., 5., 5.])
WEIGHT = np.array([1., 1.5, 2., 2.])
MID = np.array([.5, .5, .5, .5, .0, .0, .0, .0, .0, .0])
RADIUS = np.array([.46, .39, .17, .23, .72, .72, .25, .18, .22, .22])
EXTENDED = np.array([.46, .48, .20, .32, .92, .92, .33, .24, .30, .32])
VOLUME = np.array([.46, .49, .17, .32, .95, .95, .49, .38, .34, .44])
STYLE = {"asian": 1., "african": 0., "caucasian": 0.}
JOINTS = dict(pelvis="spine05", neck="neck01", head="head", jaw="jaw")
for side, code in [("left", "L"), ("right", "R")]:
    for name, original in [("eye", "eye"), ("shoulder", "upperarm01"), ("elbow", "lowerarm01"),
                           ("wrist", "wrist"), ("hip", "upperleg01"), ("knee", "lowerleg01"), ("ankle", "foot")]:
        JOINTS[side+"_"+name] = original+"."+code


def section(v, edges, y, height):
    """Convex hull of the torso's triangle-plane intersection, in metres."""
    ax, bx = edges
    mask = (v[ax, 1] > y) != (v[bx, 1] > y)
    a, b = v[ax[mask]], v[bx[mask]]
    points = a + ((y-a[:, 1]) / (b[:, 1]-a[:, 1]))[:, None] * (b-a)
    # The native A-pose puts wrists far outside the horizontal torso window.
    ring = points[np.abs(points[:, 0]) < .16*height]
    check(len(ring) >= 8 and np.abs(ring[:, 0]).max() < .158*height, "Truncated hip or waist ring")
    return float(ConvexHull(ring[:, [0, 2]]).area)


class Tape:
    def __init__(self, faces):
        self.tri = np.concatenate((faces[:, [0, 1, 2]], faces[:, [0, 2, 3]]))
        edges = np.concatenate([self.tri[:, [i, (i+1) % 3]] for i in range(3)])
        self.edges = np.unique(np.sort(edges, axis=1), axis=0).T

    def read(self, v, joints):
        h = np.ptp(v[:, 1])
        waist_y = v[BASE_MESH_WAIST_VERTICES, 1].mean()
        waist = section(v, self.edges, waist_y, h)
        # Pick the largest horizontal hull near the hip centre. The same
        # 11 planes are used when reading the exported array back.
        center = .5*(joints["left_hip"][1]+joints["right_hip"][1])
        hip, hip_y = max((section(v, self.edges, y, h), y)
                         for y in center + h*np.linspace(-.043, .027, 11))
        a, b, c = v[self.tri].transpose(1, 0, 2)
        volume = abs(np.einsum("ij,ij->", a, np.cross(b, c))/6)
        values = np.asarray([h*1000, 980.*volume, waist*1000, hip*1000])
        return values, dict(waist_y_mm=1000*waist_y, hip_y_mm=1000*hip_y, volume_m3=volume)


def body_points(model, gender, age, params):
    # Anny's named artist targets initialize the mesh, not a demographic estimate.
    macros = dict(zip(CHANNELS[:4], params[:4]), gender=gender, age=age, **STYLE)
    local = dict(zip(CHANNELS[4:], params[4:]))
    output = model(phenotype_kwargs=macros, local_changes_kwargs=local)
    v = yup(output["rest_vertices"][0, :N].numpy())
    off = np.array([0., v[:, 1].min(), 0.])
    bone_heads = yup(output["rest_bone_heads"][0].numpy())
    joints = {k: bone_heads[model.bone_labels.index(label)]-off for k, label in JOINTS.items()}
    return v-off, joints


def project_to_hmq(v, baked):
    """Static orientation diagnostic only. Production evaluation uses v."""
    base = baked["p"] / 10.
    base = base - np.array([0., base[:, 1].min(), 0.])
    scale = np.ptp(v[:, 1]) / np.ptp(base[:, 1])
    u, _, vh = np.linalg.svd(baked["rotations"])
    delta = np.einsum("ijk,ik->ij", u @ vh, v-scale*base)
    t = baked["rest"] * (np.ptp(v[:, 1]) / np.ptp(baked["rest"][:, 1])) + delta
    t[:, 1] -= t[:, 1].min()
    return t * (np.ptp(v[:, 1]) / np.ptp(t[:, 1]))


def solve(model, tape, age_map, case):
    check(case["sex"] in ("female", "male"), "Unknown sex")
    check(20 <= case["age_years"] <= 59, "Only the verified adult survey range is accepted")
    gender = float(case["sex"] == "female")
    age = age_map.morphological_to_anny_age(torch.tensor([case["age_years"]], dtype=model.dtype)).item()
    target = np.array([case["body"][k] for k in MEASURES], dtype=float)
    check(np.isfinite(target).all() and np.all(target > 0), "Nonpositive or nonfinite measurements")

    def attempt(x0, radius, factors=WEIGHT):
        def cost(x):
            measured, _ = tape.read(*body_points(model, gender, age, x))
            return np.r_[(measured-target)/factors, (x-MID)/radius]
        result = least_squares(cost, x0, bounds=(MID-radius, MID+radius), max_nfev=45, ftol=1e-7)
        result.residual = result.fun[:4]*factors
        return result

    def rank(sol):
        err = np.abs(sol.residual)/TOL
        return (not sol.success, np.max(err), np.linalg.norm(err))

    # Try a second basin only if a conservative solve fails. All sliders
    # stay in Anny's supported interval and both attempts face the same gate.
    starts = [attempt(MID, RADIUS)]
    alt = [.30, .78, .56, .50, .30, -.50, .12, .10, .08, .10]
    if not starts[0].success or rank(starts[0])[1] > 1.:
        starts.append(attempt(alt, EXTENDED))
    fit = min(starts, key=rank)
    # If limb volume alone is the blocker, use the local circumference
    # controls more heavily while restricting the muscle slider.
    if abs(fit.residual[1]) > TOL[1]:
        starts.append(attempt(alt, VOLUME, np.array([1., .45, 2., 2.])))
        fit = min(starts, key=rank)
    v, joints = body_points(model, gender, age, fit.x)
    actual, extra = tape.read(v, joints)
    missed = [k for k, e, tol in zip(MEASURES, abs(actual-target), TOL) if e > tol]
    report = dict(target=dict(zip(MEASURES, target)), measured=dict(zip(MEASURES, actual)),
                  residual=dict(zip(MEASURES, actual-target)), section=extra,
                  attempts=[dict(converged=s.success, residual=dict(zip(MEASURES, s.residual)),
                                 selected=s is fit) for s in starts],
                  params=dict(zip(CHANNELS, fit.x), gender=gender, age=age, **STYLE), iterations=fit.nfev,
                  converged=fit.success, unmet=missed, accepted=bool(fit.success and not missed))
    return report, v, joints


@torch.no_grad()
def main():
    parser = argparse.ArgumentParser()
    parser.add_argument("--cases", type=Path, default=SAMPLE)
    parser.add_argument("--out", type=Path, default=OUT)
    args = parser.parse_args()
    args.out.mkdir(parents=True, exist_ok=True)
    model, baked = make_model(), rebake()
    faces = model.faces[:NF].numpy()
    check(np.array_equal(faces, baked["F"]), "Noncorresponding HMQ order")
    tape = Tape(faces)
    age_map = SimpleShapeDistribution(model).morphological_age_mapping
    cases = json.loads(args.cases.read_text(encoding="utf-8"))["cases"]
    check(bool(cases), "No cases")
    report = dict(sample_sha256=digest(args.cases), tolerance=dict(zip(MEASURES, TOL)), cases={})
    for key, info in cases.items():
        check(re.fullmatch("[A-Za-z][A-Za-z0-9_-]{0,31}", key), "Invalid case id")
        result, v, joints = solve(model, tape, age_map, info)
        report["cases"][key] = result
        print(key, result["accepted"], result["residual"], flush=True)
        if result["accepted"]:
            path = args.out / (key+".npz")
            np.savez_compressed(path, v=v, v_age=project_to_hmq(v, baked), faces=faces,
                                uv=baked["uv"], tex=baked["tex"], **joints)
            with np.load(path, allow_pickle=False) as saved:
                reread, _ = tape.read(saved["v"], saved)
            delta = np.abs(reread-np.array(list(result["measured"].values())))
            check(delta.max() < 1e-6, "Measurement changed in transfer")
            result.update(readback_max_error=float(delta.max()), sha256=digest(path))
    # Deliberately contradictory targets for an adult torso, outside the
    # declared bounds. No artifact is generated for a rejected fit.
    inconsistent = dict(next(iter(cases.values())))
    inconsistent["body"] = dict(inconsistent["body"], waist_mm=350., hip_mm=1500.)
    report["unmet_example"] = solve(model, tape, age_map, inconsistent)[0]
    check(not report["unmet_example"]["accepted"], "Conflict was hidden")
    save_report(args.out / "fit.json", report)
    check(all(result["accepted"] for result in report["cases"].values()), "Unmet fit. Inspect fit.json")


if __name__ == "__main__":
    main()

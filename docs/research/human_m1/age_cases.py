"""Offline Anny age fixtures for fully clothed M1 tests. No images or game meshes.

Use setup_inputs.py and head_fetch.py/head_demo.py first. The four fixtures are
synthetic engineering inputs, not individual measurements. Emit only numeric
control arrays for the age-aware, fully clothed review pipeline.
"""
import argparse
from pathlib import Path
import shutil
import tempfile

from body_model import HOME, NF, make_model, rebake, check, digest, save_report
from body_fit import CHANNELS, MID, MEASURES, STYLE, Tape, body_points
from anny.shape_distribution import SimpleShapeDistribution
import torch
import numpy as np
from scipy.optimize import least_squares

import cn_check
import head
from head_fetch import DIGEST as OPEN_DIGEST

SOURCE = Path(__file__).with_name("age-cases.at")
FIXTURES = {
    "c1": ("female", 10, "bj2019", (1463, 38.1)),
    "c2": ("male", 10, "bj2019", (1458, 40.7)),
    "s1": ("female", 67, "national2020", (1544, 59.8, 864, 954)),
    "s2": ("male", 67, "national2020", (1654, 68.1, 893, 963)),
}


def read_cases():
    source = cn_check.load(SOURCE)
    check(source["format"] == "age.research.age_cases.v1", "wrong age reference format")
    cases = source["cases"]
    check(cases.keys() == FIXTURES.keys(), "wrong age fixtures")
    for name, (sex, years, ref, values) in FIXTURES.items():
        case = cases[name]
        check((case["sex"], case["age_years"], case["source"]) == (sex, years, ref), name)
        check(case["body"] == dict(zip(MEASURES, values)), name + " source changed")
    return cases


def carry_controls(folder):
    # Reuse only the verified Open expression / articulation probes, no
    # registered adult geometry, identity coefficients or adult measurements.
    src = HOME/"head"
    info = cn_check.load(src/"open-report.json")
    check(info["asset_sha256"] == OPEN_DIGEST and info["identity_count"] == 0 and
          info["probe_sha256"] == digest(src/"open-probes.npz"), "stale Open probes")
    for file in ("open-report.json", "open-probes.npz"):
        shutil.copyfile(src/file, folder/file)


def fit(model, age_map, tape, case):
    years = case["age_years"]
    gender = float(case["sex"] == "female")
    age = age_map.morphological_to_anny_age(torch.tensor([years], dtype=model.dtype)).item()
    target = case["body"]
    child = years == 10
    # Child controls use only native developmental shape, height and weight.
    # The senior survey also reports waist and hip, used as secondary targets.
    active = [0, 1] if child else [0, 1, 2, 3, 4, 5, 6, 9]
    radius = np.array([.46, .48] if child else [.46, .49, .19, .29, .89, .89, .39, .31])
    factors = np.array([1., .7] if child else [1., .9, 5., 5.])
    goal = np.array([target[k] for k in MEASURES[:len(target)]])
    initial = MID[active].copy()
    if not child:
        initial[1] = .75

    def pose(x):
        params = MID.copy()
        params[active] = x
        v, joints = body_points(model, gender, age, params)
        measured, section = tape.read(v, joints)
        return params, v, joints, measured, section

    def residual(x):
        measured = pose(x)[3]
        return np.r_[(measured[:len(goal)]-goal) / factors, (x-MID[active])/radius]

    sol = least_squares(residual, initial, bounds=(MID[active]-radius, MID[active]+radius),
                        max_nfev=60, ftol=1e-6)
    params, v, joints, measured, section = pose(sol.x)
    # Compare against the adult-age channel at the same parameters after
    # normalizing stature. An equal-height uniform scale would give zero.
    ref = age_map.morphological_to_anny_age(torch.tensor([25], dtype=model.dtype)).item()
    comparator = body_points(model, gender, ref, params)[0]
    comparator *= np.ptp(v[:,1]) / np.ptp(comparator[:,1])
    rms = 1000*np.sqrt(np.mean(np.sum((v-comparator)**2,axis=1)))
    check(rms > .1, "age did not change shape")
    errors = measured[:len(goal)]-goal
    # Display fixtures require the stature goal and a valid bounded solution.
    # The unobserved scanner protocol and density prevent accepting body mass
    # or girths as calibrated data. Keep every discrepancy visible in the report.
    checks = {"height_mm":2.}
    missed = [k for k, err in zip(MEASURES,errors) if k in checks and abs(err) > checks[k]]
    record = dict(target=target, measured=dict(zip(MEASURES,measured)),
                  residual=dict(zip(MEASURES,errors)), section=section,
                  params=dict(zip(CHANNELS,params),gender=gender,age=age,**STYLE),
                  morphology_years=years, age_shape_rms_vs_25_same_height_mm=rms,
                  converged=bool(sol.success), iterations=sol.nfev, required_tolerance=checks,
                  accepted=bool(sol.success and not missed), unmet=missed,
                  soft_targets=[k for k in target if k not in checks])
    check(record["accepted"], f"unsolved age fixture {record}")
    return record, v, joints


def emit(output, model, data):
    body_dir, head_dir = output/"body", output/"head"
    body_dir.mkdir()
    head_dir.mkdir()
    carry_controls(head_dir)
    age_map = SimpleShapeDistribution(model).morphological_age_mapping
    base = rebake()
    q = model.faces.numpy()[:NF]
    check(np.array_equal(q,base["F"]), "unexpected HM08 topology")
    tape = Tape(q)
    src = head.read_source(head.WHEEL)
    roi = head.regions(src[0])
    body_report = dict(sample_sha256=digest(SOURCE), cases={},
                       scope="Offline age controls. Full opaque sportswear and trousers required for review.",
                       soft_targets="Mass estimated from volume at 980 kg/m3. Senior waist/hip use horizontal hulls.")
    head_report = dict(data_sha256=digest(SOURCE), wheel_sha256=head.WHEEL_SUM, cases={},
                       model="Native Anny age shapes with local eyelid contact estimates and scaled Face Units",
                       limitation="No head measurements fitted. No inference on age appearance accuracy.")
    for name, case in data.items():
        record, v, joints = fit(model, age_map, tape, case)
        body_path = body_dir/(name+".npz")
        np.savez_compressed(body_path, v=v, faces=q, uv=base["uv"], tex=base["tex"], **joints)
        record["sha256"] = digest(body_path)
        body_report["cases"][name] = record
        measurements = head.measure(v,roi)
        # Preserve each native age head. Adjust expression displacement to
        # the head's local cheek-to-chin scale rather than scaling the body.
        lower = measurements["lower_face_mm"]
        ratio = lower / head.measure(src[0],roi)["lower_face_mm"]
        actions = {k: a*ratio for k,a in src[3].items()}
        shape = head.outputs(v,q,(*src[:3],actions))
        lip = [1000*np.linalg.norm(p[520]-p[523]) for p in (v,shape["mouth"])]
        check(lip[1] > lip[0]+2. and np.isfinite(shape["eyes"]).all(), "inactive jaw or invalid eyes")
        head_path = head_dir/(name+".npz")
        np.savez_compressed(head_path, **shape)
        with np.load(head_path, allow_pickle=False) as h, np.load(body_path, allow_pickle=False) as b:
            check(np.array_equal(h["v"],b["v"]) and np.array_equal(h["faces"],b["faces"]), "misregistered head")
            reread, _ = tape.read(b["v"], b)
            check(np.allclose(reread,list(record["measured"].values()),rtol=0,atol=1e-7), "measurement drift")
        head_report["cases"][name] = dict(source_body_sha256=record["sha256"], output_sha256=digest(head_path),
                                          observed_mm=measurements, lip_aperture_mm=lip, action_scale=ratio,
                                          eyeball_radius_mm=(shape["eye_radius"]*1000).tolist())
        print(name,record["params"]["age"],record["residual"],"lip mm",lip,flush=True)
    save_report(body_dir/"fit.json",body_report)
    save_report(head_dir/"head-report.json",head_report)


@torch.no_grad()
def main():
    cli = argparse.ArgumentParser(description=__doc__)
    cli.add_argument("--out", type=Path, default=HOME/"ages-v1")
    out = cli.parse_args().out
    check(not out.exists(), "Select a new output directory with --out")
    cases = read_cases()
    model = make_model()
    with tempfile.TemporaryDirectory(dir=out.parent) as folder:
        stage = Path(folder)/"fixtures"
        stage.mkdir()
        emit(stage,model,cases)
        stage.rename(out)
    print("Verified",list(cases),out)


if __name__ == "__main__":
    main()

"""Re-evaluate H1.4 outputs against independent Anny pose, area and mass checks."""
import json
from types import SimpleNamespace
import numpy as np
from body_model import N, NF, OUT, check, digest, make_model, save_report, torch, yup
from body_fit import CHANNELS, JOINTS, MEASURES, SAMPLE, STYLE, TOL, Tape
from anny.anthropometry import Anthropometry


@torch.no_grad()
def main():
    model = make_model()
    fit = json.loads((OUT / "fit.json").read_bytes())
    source = json.loads(SAMPLE.read_bytes())
    check(digest(SAMPLE) == fit["sample_sha256"], "Input data changed since fit")
    check(set(source["cases"]) == set(fit["cases"]), "Missing cases")
    conflict = fit["unmet_example"]
    check(not conflict["accepted"] and {"waist_mm", "hip_mm"} <= set(conflict["unmet"]),
          "Expected unresolved constraints")
    tape = Tape(model.faces[:NF].numpy())
    # Keep the closed body only. Eyeballs, tongue and unused helper points must
    # not contribute to mass, height or triangle orientation.
    anthropometry = Anthropometry(SimpleNamespace(faces=torch.as_tensor(tape.tri),
                                                  base_mesh_vertex_indices=torch.arange(N)))
    summary = {}
    for key, case in source["cases"].items():
        path = OUT / (key+".npz")
        report = fit["cases"][key]
        check(report["accepted"] and report["sha256"] == digest(path), f"{key} rejected or changed")
        check(report["target"] == case["body"], "Survey row changed")
        p = report["params"]
        check(all(p[k] == value for k, value in STYLE.items()), "Artist prior changed")
        macro = {k: p[k] for k in CHANNELS[:4] + ["gender", "age", *STYLE]}
        local = {k: p[k] for k in CHANNELS[4:]}
        evaluated = model(phenotype_kwargs=macro, local_changes_kwargs=local)
        raw = evaluated["rest_vertices"][:, :N]
        v = yup(raw[0].numpy())
        v[:, 1] -= v[:, 1].min()
        with np.load(path, allow_pickle=False) as saved:
            check(saved["v"].shape == (N, 3) and saved["faces"].shape == (NF, 4), "Invalid control cage")
            check(np.array_equal(saved["faces"], model.faces[:NF].numpy()), "Lost face order")
            check(np.isfinite(saved["v_age"]).all(), "Invalid projected diagnostic")
            check(all(np.isfinite(saved[k]).all() for k in JOINTS), "Non-finite joint")
            check(saved["left_eye"][0] > 0 > saved["right_eye"][0], "Swapped eyes")
            error = np.linalg.norm(v-saved["v"], axis=1).max()
            check(error < 1e-7, "Failed deterministic coefficient replay")
            measured, _ = tape.read(saved["v"], saved)
            residual = np.abs(measured-np.array([case["body"][k] for k in MEASURES]))
            check(np.all(residual <= TOL), "Unmet measurement constraints")
            a, b, c = saved["v"][tape.tri].transpose(1, 0, 2)
            area = .5*np.linalg.norm(np.cross(b-a, c-a), axis=1).min()
            check(area > 1.e-12, "Degenerate triangle")
        reference = anthropometry(raw)
        check(abs(measured[0]-1000*reference["height"].item()) < 1e-6, "Anny height disagreement")
        check(abs(measured[1]-reference["mass"].item()) < 1e-6, "Anny mass disagreement")
        summary[key] = dict(replay_max_error_mm=float(error*1000), min_area_mm2=float(area*1e6),
                            anny_height_mm=reference["height"].item()*1000,
                            anny_mass_kg=reference["mass"].item(),
                            anny_original_waist_path_mm=reference["waist_circumference"].item()*1000,
                            age_horizontal_waist_mm=measured[2])
    save_report(OUT/"verification.json", summary)
    print("PASS", list(summary), "and contradictory-case rejection")


if __name__ == "__main__":
    main()

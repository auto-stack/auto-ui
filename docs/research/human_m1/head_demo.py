"""Numerical checks on the public CC BY FLAME 2023 Open browser data.

No voice, video, audio model, textures or external scripts. We deliberately
exclude all non-original mesh vertices before testing the 5,023-point head.
See the accompanying attribution and model use conditions in the output.
"""
import json
from hashlib import sha256
import numpy as np

from head_fetch import DIR, BLOB, TABLE, matches, DIGEST, SCHEMA
from head_open import OpenHead, PAPER, LICENSE

MIRROR = "https://github.com/callabledev/callable-lipsync/tree/08a9b3c6e31ee67f2362f2c4afc4666133f44c82"
OUT = DIR.parents[1] / "head"


class BrowserOpen(OpenHead):
    def __init__(self):
        table, binary = DIR / "flame-table.json", DIR / "open.bin"
        if not matches(table, TABLE) or not matches(binary, BLOB):
            raise ValueError("model or manifest differs from pinned Git objects")
        payload = binary.read_bytes()
        if sha256(payload).hexdigest() != DIGEST or sha256(table.read_bytes()).hexdigest() != SCHEMA:
            raise ValueError("unexpected SHA-256")
        doc = json.loads(table.read_bytes())
        n = doc["skin_vertices"]
        arrays = {key: np.frombuffer(payload, "<f4" if item["dtype"]=="float32" else "<u2",
                                    np.prod(item["shape"]), item["offset"]).reshape(item["shape"])
                  for key,item in doc["arrays"].items() if key!="colors"}
        self.identity_count = 0
        self.base = arrays["template"][:n].astype(float)
        f = arrays["faces"]
        self.faces = f[(f<n).all(axis=1)].astype(int)
        self.reg = arrays["jreg"][:,:n].astype(float)
        self.weights = arrays["weights"][:n].astype(float)
        self.shape = arrays["expr"].reshape(100,-1,3)[:,:n].transpose(1,2,0).astype(float)
        self.pose = arrays["posedirs"].reshape(36,-1,3)[:,:n].transpose(1,2,0).astype(float)
        if (n!=5023 or self.faces.shape!=(9976,3) or not np.allclose(self.reg.sum(1),1)
                or not np.allclose(self.weights.sum(1),1)):
            raise ValueError("invalid FLAME geometry or joints")


def run():
    model = BrowserOpen()
    v = model.forward()
    joints = model.reg @ v
    eyes = joints[[4,3]]
    args = {"mouth":{"jaw":.12},"emotion":{"expression":[1.4]},
            "gaze":{"gaze":.24}, "turn":{"turn":.23}}
    xyz, report = {}, {}
    for key, params in args.items():
        posed = model.forward(**params)
        mm = np.linalg.norm(posed-v,axis=1)*1000.
        if not np.isfinite(mm).all() or mm.max() < .001 or not np.array_equal(model.forward(), v):
            raise ValueError("invalid control or failed reset "+key)
        xyz[key] = posed
        report[key] = dict(inputs=params,rms_mm=np.sqrt(np.mean(mm**2)),
                           max_mm=mm.max(),reset_max_mm=0.,
                           count_over_001mm=int((mm>.001).sum()),
                           mean_mm_by_joint=(mm @ model.weights / model.weights.sum(0)).tolist())
    try:
        model.forward(identity=[.1])
    except ValueError:
        pass
    else:
        raise RuntimeError("identity input accepted without an identity basis")
    OUT.mkdir(exist_ok=True,parents=True)
    np.savez_compressed(OUT/"open-probes.npz",v=v,faces=model.faces,weights=model.weights,
                        eyes=eyes,joints=joints,**xyz)
    data={"source":MIRROR+"/examples/browser/assets", "asset_sha256":DIGEST,
          "manifest_sha256":SCHEMA, "publisher_credit":MIRROR.replace("/tree/","/blob/")+"/README.md#L408",
          "probe_sha256":sha256((OUT/"open-probes.npz").read_bytes()).hexdigest(),
          "original":"FLAME 2023 Open, Max-Planck-Gesellschaft", "citation":PAPER,
          "terms":LICENSE,"license":"https://creativecommons.org/licenses/by/4.0/",
          "changes":"Float64 CPU evaluation. Kept only first 5023 vertices and their triangles.",
          "limitation":"CC BY redistribution with 100 expression axes and 36 pose axes. No identity basis. Not the full original ZIP.",
          "expression_count":model.shape.shape[2],"identity_count":0,
          "rejected_identity_input":True,"vertex_count":len(v),"triangles":len(model.faces),
          "joint_order":["root","neck","jaw","left_eye","right_eye"],"controls":report}
    (OUT/"open-report.json").write_text(json.dumps(data,indent=2,allow_nan=False)+"\n",encoding="utf-8")
    print(json.dumps(report,indent=2,allow_nan=False))


if __name__=="__main__":
    run()

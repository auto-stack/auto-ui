"""Numerical read-back, independent controls, negative cases and baseline comparison."""
from hashlib import sha256
import json
import numpy as np

import cn_check
import head
from head_demo import BrowserOpen, OUT


def require(condition, message):
    if not condition:
        raise ValueError(message)


def reject(action):
    try:
        action()
    except ValueError:
        return
    raise AssertionError("unexpected input accepted")


def check_openset():
    model = BrowserOpen()
    with np.load(OUT/"open-probes.npz", allow_pickle=False) as a:
        require(np.array_equal(a["v"],model.forward()),"neutral readback")
        require(np.array_equal(a["faces"],model.faces),"topology readback")
        inputs = cn_check.load(OUT/"open-report.json")["controls"]
        metrics = {}
        for name, cfg in inputs.items():
            require(np.array_equal(a[name],model.forward(**cfg["inputs"])),name+" readback")
            require(np.isfinite(a[name]).all(),"non-finite state")
            require(np.array_equal(a["v"],model.forward()), name+" reset")
            delta = 1000*np.linalg.norm(a[name]-a["v"],axis=1)
            metrics[name] = {
                "upper_eye_max_mm":np.max(delta[model.weights[:,3:].sum(axis=1)>.99]),
                "other_skin_max_mm":np.max(delta[model.weights[:,3:].sum(axis=1)<.01]),
                "max_mm":np.max(delta),
            }
        require(metrics["gaze"]["other_skin_max_mm"]<.01,"gaze moved non-ocular surface")
        require(metrics["mouth"]["upper_eye_max_mm"]<.01,"jaw moved eyes")
        require(metrics["gaze"]["upper_eye_max_mm"]>1,"gaze failed")
        require(metrics["mouth"]["other_skin_max_mm"]>5,"jaw failed")
        require(np.linalg.matrix_rank(np.stack([(a[name]-a["v"]).ravel()
                                                for name in inputs]))==4,"duplicated control")
    reject(lambda:model.forward(identity=[1]))
    reject(lambda:model.forward(expression=[0]*101))
    reject(lambda:model.forward(expression=[np.nan]))
    reject(lambda:model.forward(jaw=np.inf))
    return metrics


def check_fits():
    samples = cn_check.load(head.HERE/"cn-adults.at")
    cn_check.verify(samples)
    report = cn_check.load(OUT/"head-report.json")
    source = head.read_source(head.WHEEL)
    roi = head.regions(source[0])
    findings = {}
    for key, case in samples["cases"].items():
        row = report["cases"][key]
        file = OUT/(key+".npz")
        require(sha256(file.read_bytes()).hexdigest()==row["output_sha256"],key+" hash")
        body_path = OUT.parent/"body"/(key+".npz")
        require(sha256(body_path.read_bytes()).hexdigest()==row["source_body_sha256"],"stale body")
        with np.load(body_path,allow_pickle=False) as b, np.load(file,allow_pickle=False) as fitted:
            original = b["v"][:head.N].astype(float)
            v, q = fitted["v"], fitted["faces"]
            require(np.array_equal(q,b["faces"]), key+" face order")
            locked = fitted["neck_blend"]==0
            require(np.array_equal(original[locked],v[locked]),key+" body changed")
            require((np.abs(np.array(list(row["controls"].values())))<=1).all(), key+" range")
            require(np.array_equal(v,head.fitted(original,row["goal_mm"],source)[0]),key+" repeat")
            measure = head.measure(v,roi)
            error = head.difference(measure,samples["head"][case["sex"]]["fit"])
            require(max(abs(x) for x in error.values())<1., key+" fit")
            require(abs(original[:,1].max()-v[:,1].max())<.0001,key+" stature")
            require(np.array_equal(head.pupils(v)[:,0],fitted["eyes"][:,0]),key+" eyes")
            require(np.linalg.norm(fitted["mouth"][520]-fitted["mouth"][523])>.01,key+" aperture")
            require(("external_group_residual_mm" in row) == (case["age_years"]==22),key+" age")
            # Distinguish repeated-point/zero-area defects from geometric outliers.
            tri = np.vstack((q[:,[0,1,2]],q[:,[0,2,3]]))
            tri = tri[np.isin(tri,fitted["indices"]).any(axis=1)]
            metrics = {}
            for name in ["v","mouth","smile"]:
                a,bp,c = fitted[name][tri].transpose(1,0,2)
                areas = .5e6*np.linalg.norm(np.cross(bp-a,c-a),axis=1)
                require(np.isfinite(areas).all() and areas.min()>1e-8,key+" degenerate")
                metrics[name] = {"triangles":len(tri), "min_area_mm2":areas.min()}
            findings[key] = metrics
    reject(lambda:head.fitted(original,{**row["goal_mm"], "face_width_mm":150},source))
    reject(lambda:head.fitted(original,{**row["goal_mm"], "alare_mm":np.nan},source))
    reject(lambda:head.fitted(original,{**row["goal_mm"], "ipd_mm":-1},source))
    return findings


def compare():
    raw = (head.HERE.parents[2]/"crates/autographics-prototype/src/asset3d/human/hm08.hmq").read_bytes()
    require(sha256(raw).hexdigest()=="5aa5556e0ee951fff6599c06d7565f623c030ab31d022dd072622b51f9262972",
            "historical control mesh changed")
    legacy = np.frombuffer(raw, "<f4",head.N*3,256).reshape(-1,3)
    def profile(v):
        return float((v[297,2]-v[5225,2])*1000)
    return {"original_mpfb2_mm":profile(head.read_source(head.WHEEL)[0]),"old_hmq1_mm":profile(legacy)}


if __name__=="__main__":
    result = {"open_probe":check_openset(), "fit_readback":check_fits(),
              "profile_297_minus_5225":compare(), "rejections":7}
    (OUT/"head-check.json").write_text(json.dumps(result,indent=2,allow_nan=False)+"\n",encoding="utf8")
    print("Verified independent FLAME controls, four HM08 head fits, seven invalid inputs")

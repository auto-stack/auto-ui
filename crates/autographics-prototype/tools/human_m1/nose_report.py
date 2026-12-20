"""Read paired AGE files, check fitted parameters, measure projections and export the review."""
from argparse import ArgumentParser
from functools import cache
from pathlib import Path
from statistics import fmean

import numpy as np

from bake import AGE, write_json
from mv_measure import digest, read_json
from nose_fit import CALIBRATE, FEATURES, VIEWS, box, observed, provenance, reference
from nose_topology import CAP, OUT, mirror, validate
from nose_views import CENTRES
from surface import hm08, refine
from verify import require
from verify_nose import _glb, verify

LABELS = dict(width="双孔暗区平均宽", height="双孔暗区平均高", gap="两孔暗区内缘间距",
              tilt_l="画面左孔外倾角", tilt_r="画面右孔外倾角", projection="鼻唇凹点后退",
              bridge="鼻尖上方一标尺处后退", underside="鼻尖下方半标尺处后退")
NOTES = {
    "front":"正面暗区有多宽，除了模型开口，还取决于鼻翼遮挡与照明。",
    "left":"参考与实机的实际转角有差异。近侧鼻翼下缘、鼻尖至鼻小柱的弧度可供目视比较。",
    "profile":"标尺取鼻尖至鼻唇凹点的垂直距离，沿轮廓测水平后退量。这三项没有覆盖侧面鼻孔形状。",
    "right":"远侧鼻孔被部分遮挡。对比近侧鼻翼沟和孔缘，注意轮廓过渡与高光。",
    "low":"观察鼻小柱、两孔内缘及外侧孔缘厚度。参考图的真实仰角未知。",
    "base":"只比较可见暗区。生成图的仰角和透视与实机有差异，不能据此反推鼻腔深度。"
}


@cache
def rowmap():
    # split() sorts by welded point ID, then UV. Check the original HM08
    # landmarks have a unique row. All inserted controls follow these IDs.
    v,f,uv,*_=hm08()
    _,quads,tex=refine(v,f,uv)
    rows=np.unique(np.column_stack([quads.ravel(),tex.reshape(-1,2)]),axis=0)[:,0]
    mapping=np.searchsorted(rows,np.arange(len(v)))
    for ids in [OUT,CAP,mirror()[OUT],mirror()[CAP]]:
        require(np.all(np.isin(rows,ids).sum()==len(ids)), "Ambiguous rim landmarks")
    return mapping


def recess(path):
    """Distance from outer ring centroid to sealed floor, along the same local axis."""
    p=_glb(path)[0]["p"].astype(float)*1000
    axis=np.array([0.,1.,-.39])
    axis/=np.linalg.norm(axis)
    out={}
    for side,ix in (("positive",rowmap()),("negative",rowmap()[mirror()])):
        rim,cap=p[ix[OUT]],p[ix[CAP]]
        require((rim[:,0]>0).all() if side=="positive" else (rim[:,0]<0).all(),"Unexpected rim order")
        require(np.ptp(rim[:,0])<17. and np.ptp(cap[:,0])<10.,"Unexpected M1 landmark spread")
        out[side]=float((cap.mean(0)-rim.mean(0))@axis)
    return out


def compare(view,readings):
    result=dict(box=box(view),method="auto",note=NOTES[view],metrics=[])
    if view not in CALIBRATE:
        result["method"]="visual"
        return result
    fields=FEATURES[view]
    angles=() if view=="profile" else ("tilt_l","tilt_r")
    for k in (*fields,*angles):
        angle=k.startswith("tilt")
        values={stage:ob[view]["features"].get(k) for stage,ob in readings.items()}
        if not angle:
            require(all(x is not None for x in values.values()),"Missing comparison "+view+"/"+k)
            values={s:float(v)*100 for s,v in values.items()}
        unit="°" if angle else "占标尺 %" if view=="profile" else "占中心距 %"
        result["metrics"].append(dict(label=LABELS[k],unit=unit,method="auto",**values))
    errs={s:fmean(abs(d[s]-d["reference"]) for d in result["metrics"][:len(fields)])
          for s in ["before","after"]}
    quality=min(p[view]["confidence"] for p in readings.values())
    result.update(ratio_mae=errs,min_stability=quality)
    result["note"]=(f'三项比例平均绝对差 {errs["before"]:.2f} → {errs["after"]:.2f} 个百分点。'
                    +result["note"])
    if quality<.30:
        result["note"]+=" 该组有读数对阈值或左右光差敏感，仅作趋势参考。"
    return result


def evaluate(root,exe=AGE):
    validation=verify(root,exe)
    report=dict(people={},frame_count=validation["frame_count"],validation=validation)
    for key in CENTRES:
        path=root/"controls"/(key+".at")
        rec=read_json(path)
        validate(rec["parameters"])
        require(all(rec[k]==v for k,v in provenance(root,key,exe).items()),"Changed source or engine")
        require(digest(root/"refs"/(key+".png"))==rec["reference_sha256"],"Changed AI reference")
        require(digest(root/"after"/(key+".glb"))==rec["glb_sha256"],"Changed mesh")
        obs={"reference":reference(root,key)}
        depth={}
        for phase in ["before","after"]:
            obs[phase]=observed(root/phase,key,VIEWS)
            depth[phase]=recess(root/phase/(key+".glb"))
        run=read_json(root/"fit"/key/"search.json")
        chosen,=[t for t in run["attempts"] if t["gain"]==rec["gain"]]
        require(chosen["parameters"]==rec["parameters"] and chosen["glb_sha256"]==rec["glb_sha256"],
                "Mismatched fit or trial")
        require(chosen["score"]==min(t["score"] for t in run["attempts"] if "score" in t),
                "Wrong trial selected")
        require(all(obs["after"][v]==chosen["measurements"][v] for v in CALIBRATE),
                "Replay did not reproduce the trial measurements")
        views={v:compare(v,obs) for v in VIEWS}
        report["people"][key]=dict(views=views,readings=obs,depth_proxy_mm=depth,
                control_sha256=digest(path),fit_gain=rec["gain"],reference_sha256=rec["reference_sha256"])
        print(key,"depth",depth)
        for name in CALIBRATE:
            print(key,name,views[name]["ratio_mae"],"min stability",round(views[name]["min_stability"],3))
    return report


if __name__=="__main__":
    cli=ArgumentParser(description=__doc__)
    cli.add_argument("root",type=Path)
    cli.add_argument("--write",action="store_true")
    cli.add_argument("--exe",type=Path,default=AGE)
    args=cli.parse_args()
    output=evaluate(args.root.resolve(),args.exe.resolve())
    report=args.root/"report.json"
    if args.write:
        write_json(report,output)
    else:
        require(read_json(report)==output,"Changed nose report")

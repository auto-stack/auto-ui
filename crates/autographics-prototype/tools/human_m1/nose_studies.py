"""Two-stage test: reconstruct high-resolution targets, then recover bounded AGE controls."""
from argparse import ArgumentParser
from hashlib import sha256
from pathlib import Path
from tempfile import TemporaryDirectory
import shutil

import numpy as np

from bake import AGE,atom,call,write_json
from mv_measure import digest,read_json,rgb
from nose_contours import compare as compare_curve,describe
from nose_fine import prepare,plate,SPEC,FINE_CREDIT
from nose_fit import VIEWS,observed,CALIBRATE,box
from nose_report import compare
from nose_scan import project
from nose_shape3 import Nasal
from nose_skin import apply
from nose_views import CENTRES,world
from verify import require
from verify_nose import inspect_mesh,_glb


def compare_surfaces(coarse,high,xyz,params,original_count):
    """Novel high-resolution vertices vs triangles, and withheld same-index matches."""
    new=high.rows[high.unique]>=original_count
    sample=high.mask&new
    # Positions in mm relative to the same old camera target, never re-registered.
    p=xyz[sample]
    q=coarse.p+coarse.tip
    require(len(p)>3000 and np.isfinite(p).all(),"Insufficient high-resolution probes")
    before=q.copy()
    after=q+coarse.displacement(params)
    weights=high.areas[sample]
    def error(fit):
        hit,ns,idx=project(fit,coarse.tri,p)
        d=np.linalg.norm(hit-p,axis=1)
        return dict(rms_mm=float(np.average(d*d,weights=weights)**.5),
                    median_mm=float(np.median(d)),p95_mm=float(np.percentile(d,95)),
                    peak_mm=float(d.max()),within_05mm=float(np.mean(d<=.5)))
    return dict(added_probe_vertices=len(p),base=error(before),recovered=error(after))


def capture(root,folder,letter,key,blob,exe):
    folder.mkdir(parents=True,exist_ok=True)
    stage="stage.age3d.at"
    if not (folder/stage).exists():
        shutil.copyfile(root/stage,folder/stage)
    path=folder/(letter+".glb")
    with path.open("xb") as f:
        f.write(blob)
    scene=world(root.parent/"multiview",key)
    scene["shots"]=scene["shots"][:6]
    scene["entities"][1]["asset"]["source"]=path.name
    atom(exe,folder,letter,scene)
    report=call(exe,folder,"check",letter+".age3d.at",folder/letter,"--ssaa",2)
    require(report["passed"] and tuple(s["name"] for s in report["shots"])==VIEWS and
            all(s["subjects"][key]>0 for s in report["shots"]),"Incomplete fine view")
    return digest(path)


def build(root,letter,exe,verify=False):
    directory=root/"studies"
    path=directory/(letter+".at")
    if not verify and path.exists():
        raise FileExistsError(path)
    low,high,delta,settings=prepare(root,letter)
    key=low.key
    model=Nasal(root,key)
    # Freeze the high-density target before estimating the low-dimensional parameters.
    fine=apply(high.write_delta(delta,FINE_CREDIT),key,.84)
    with TemporaryDirectory(dir=root) as tmp:
        test=Path(tmp)/(key+".glb")
        test.write_bytes(fine)
        mesh=_glb(test)[0]
        fine_check=inspect_mesh(test)
        world_vertices=mesh["p"].astype(float)*1000.
        original_count=low.doc["accessors"][low.prim["attributes"]["POSITION"]]["count"]
        xyz=world_vertices[high.rows[high.unique]]-1000.*np.array(CENTRES[key])
        p=world_vertices[low.rows[low.unique]]-1000.*np.array(CENTRES[key])
        target=p-(low.p+low.tip)
        if verify:
            params=read_json(path)["parameters"]
        else:
            params=model.project(target)
        param=model.make(params,.84)
        test.write_bytes(param)
        param_check=inspect_mesh(test)
    results=compare_surfaces(model,high,xyz,params,original_count)
    use=model.mask&(np.arange(len(model.p))%5==0)
    def rms(d):
        return float(np.average((d[use]**2).sum(1),weights=model.areas[use])**.5)
    simple=model.project(target,False)
    results.update(coordinates_held=int(use.sum()),base_coordinate_mm=rms(target),
                   analytic_coordinate_mm=rms(target-model.displacement(simple)),
                   recovered_coordinate_mm=rms(target-model.displacement(params)))
    meta=dict(version=3,actor=key,reference_sha256=digest(directory/(letter+".png")),
              base_sha256=sha256(model.original).hexdigest(),basis_sha256=digest(root/"basis"/(key+".npz")),
              spec_sha256=digest(SPEC),renderer_sha256=digest(exe),parameters=params,skin=.84,
              detail_sha256=sha256(fine).hexdigest(),param_sha256=sha256(param).hexdigest(),
              source=settings,surface=results,checks=dict(detail=fine_check,param=param_check))
    if not verify:
        for phase,blob in (("detail",fine),("param",param)):
            capture(root,directory/phase,letter,key,blob,exe)
        write_json(path,meta)
    else:
        require(read_json(path)==meta,"Drift in study "+letter)
    for variant in ("detail","param"):
        require(digest(directory/variant/(letter+".glb"))==meta[variant+"_sha256"],"Study GLB drift")
    require(digest(directory/"detail"/(letter+".age3d.at"))==digest(directory/"param"/(letter+".age3d.at")),
            "Study cameras differ")
    print(letter,results,flush=True)


def study_report(root,letter):
    folder=root/"studies"
    path=folder/(letter+".at")
    meta=read_json(path)
    image=folder/(letter+".png")
    require(meta["reference_sha256"]==digest(image),"Changed AI plate")
    goal,ref=plate(image)
    readings=dict(reference=goal)
    curves=dict(reference=ref)
    versions=dict(before="detail",after="param")
    for phase,kind in versions.items():
        require(meta[kind+"_sha256"]==digest(folder/kind/(letter+".glb")),"Changed study model")
        readings[phase]=observed(folder/kind,letter,VIEWS)
        curves[phase]={v:describe(rgb(folder/kind/letter/(v+".png")),v) for v in CALIBRATE}
    views={}
    for v in VIEWS:
        if v not in CALIBRATE:
            views[v]=compare(v,readings)
            continue
        missing=[stage for stage in curves if not curves[stage][v]["ok"]]
        if missing:
            label=dict(reference="AI 参考",before="精细模型",after="参数模型")
            detail="、".join(label[p] for p in missing)
            views[v]=dict(method="visual",box=box(v),metrics=[],note=detail+"的分割不稳定，保留目视对照。")
            continue
        row=compare(v,readings)
        shape={stage:compare_curve(ref[v],curves[stage][v]) for stage in versions}
        require(all(d["ok"] for d in shape.values()),"Failed shape comparison")
        row["extra_mae"]=dict(label="轮廓误差",unit="百分点",
                              **{s:100*q["error"] for s,q in shape.items()})
        row["note"]="精细与参数两版分别对照 AI 图。"+row["note"]
        views[v]=row
    result=meta["surface"]
    print(letter,[(k,[round(n,2) for n in v.get("ratio_mae",{}).values()]) for k,v in views.items()])
    return dict(label=meta["source"]["source"]["label"],views=views,readings=readings,
                reference_sha256=digest(image),control_sha256=digest(path),surface=result,
                summary=[dict(label=label,value=value,unit=unit) for label,value,unit in [
                    ("新增评测顶点",result["added_probe_vertices"],"个"),
                    ("底座到精细目标 RMS",result["base"]["rms_mm"],"mm"),
                    ("参数模型残差 RMS",result["recovered"]["rms_mm"],"mm"),
                    ("表面距离 P95",result["recovered"]["p95_mm"],"mm")]])


if __name__=="__main__":
    cli=ArgumentParser(description=__doc__)
    cli.add_argument("root",type=Path)
    cli.add_argument("phase",choices=("build","report","verify"))
    cli.add_argument("--letter",choices=list("abc"))
    cli.add_argument("--exe",type=Path,default=AGE)
    args=cli.parse_args()
    root=args.root.resolve()
    if args.phase!="report":
        for name in args.letter or "abc":
            build(root,name,args.exe.resolve(),args.phase=="verify")
    if not args.letter:
        results={letter:study_report(root,letter) for letter in "abc"}
        path=root/"studies"/"measurements.json"
        if path.exists():
            require(read_json(path)==results,"Study report drift")
        else:
            write_json(path,results)

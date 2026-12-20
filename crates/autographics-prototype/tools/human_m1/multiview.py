"""From multi-view AI sculpture plates to paired AGE captures and replayable controls."""
import argparse
from copy import deepcopy
from functools import partial
from pathlib import Path
import shutil

import numpy as np

from bake import AGE, atom, call, preflight, write_json
from revision import ALL, CREDIT, CREDITS, paths, sculpt, transfer, emit
from sculpt import measure as head_dimensions, SETTINGS
from outfit import build
from body_inverse import fit as fit_body, apply as apply_body, metrics as body_metrics
from face_inverse import fit as fit_face, apply as apply_face, FRONT, SIDE
from mv_measure import FIT, BANDS, digest, read_json, slots, references, renders, finite_value

MANIFEST=Path(__file__).with_name("multiview.at")
FORMATS={"face":FRONT,"oblique":FRONT,"profile":SIDE,
         "front":tuple(BANDS),"back":tuple(BANDS),"side":tuple(BANDS)[1:]}
POSE=("arm_span","stance")


def compare_features(view,reference,initial,current,fields=None):
    """Use the identical intersection for both errors. Never replace a missing value with 0."""
    names=fields if fields is not None else FORMATS[view]
    a,b,c=[v.get("features",{}) for v in (reference,initial,current)]
    common=[k for k in names if all(finite_value(t.get(k)) for t in (a,b,c))]
    pairs={k:dict(reference=a[k],before=b[k],after=c[k]) for k in common}
    def score(d):
        return float(100*np.mean([abs(d[k]-a[k]) for k in common])) if common else None
    return dict(n=len(common),before=score(b),after=score(c),values=pairs,
                missing=[k for k in names if k not in common])


def objective(target,before,after,region):
    views=FIT[:2] if region=="head" else FIT[2:]
    scores=[]
    for v in views:
        row=compare_features(v,target[v],before[v],after[v])
        original=compare_features(v,target[v],before[v],before[v])
        if row["n"]!=original["n"] or row["n"]<2:
            return None
        scores.append(row["after"])
    value=float(np.mean(scores))
    if region=="body":
        v="front"
        pose=compare_features(v,target[v],before[v],after[v],POSE)
        prior=compare_features(v,target[v],before[v],before[v],POSE)
        if pose["n"]!=prior["n"]:
            return None
        # Posture is secondary and never part of the reported width error.
        if pose["n"]:
            value+=.10*pose["after"]
    return value


def capture(exe,world,out,baseline=None,scale=2):
    args=["check",world.resolve(),out.resolve(),"--masks","subjects"]
    if scale==2:
        args+=["--ssaa",2]
    if baseline:
        args+=["--baseline",baseline.resolve()]
    report=call(exe,out.parent,*args)
    if not report["passed"]:
        raise ValueError("AGE inspection failed "+world.stem)
    return report


def setup(root,exe):
    before=root/"before"
    before.mkdir(exist_ok=True)
    for key in ALL:
        old=root.parent/"revision2"
        report=before/key/"report.json"
        if not report.exists():
            capture(exe,old/(key+".age3d.at"),before/key,old/key)
        result=read_json(report)
        if not result["passed"] or len(result["shots"])!=18 or any(
            s["inspection"]["baseline_mae"]!=0 or "subject_masks" not in s
            or digest(before/key/s["file"])!=digest(old/key/s["file"]) for s in result["shots"]):
            raise ValueError("Baseline or mask capture changed for "+key)
    print("Paired 144 reference renders and subject passes",flush=True)


def neutral(root,key):
    inputs,ref=paths(key,root.parent/"ages-v1")
    preflight(inputs,[key],"transfer",reference=ref)
    with np.load(inputs/"body"/(key+".npz"),allow_pickle=False) as body, \
            np.load(inputs/"head"/(key+".npz"),allow_pickle=False) as head:
        body,head,case,stats=sculpt(key,body,head,read_json(ref)["cases"][key])
    old=root.parent/"revision2"
    info=read_json(old/"metadata.json")
    if info["settings_sha256"]!=digest(SETTINGS) or info["people"][key]["variant"]!=case:
        raise ValueError("Source preset changed")
    return body,head,case,inputs,read_json(old/(key+".json")),stats


def deformed(key,src,controls):
    b,h,case=src[:3]
    if controls["body"].get("key")!=key:
        raise ValueError("Body controls do not match this actor")
    b1,h1=apply_body(b,h,controls["body"])
    h1,style=apply_face(key,h1,case,controls["head"])
    checks=body_metrics(b,b1,key,h,h1)
    if abs(checks["height_after_mm"]-checks["height_before_mm"])>.02:
        raise ValueError("Changed stature")
    if abs(checks["volume_after_m3"]/checks["volume_before_m3"]-1)>.047:
        raise ValueError("Changed volume beyond the review envelope")
    if checks["waist_hip_after_mm"] is not None:
        delta=np.array(checks["waist_hip_after_mm"])-checks["waist_hip_before_mm"]
        if np.abs(delta).max()>33:
            raise ValueError("Excessive adult circumference shift")
    return b1,h1,style,checks


def stage(root,folder):
    folder.mkdir(exist_ok=True,parents=True)
    src=root.parent/"revision2"/"stage.age3d.at"
    dest=folder/src.name
    if not dest.exists():
        shutil.copyfile(src,dest)
    if digest(src)!=digest(dest):
        raise ValueError("Review stage changed")


def render(root,key,src,controls,folder,exe,trial=False):
    b,h,style,checks=deformed(key,src,controls)
    h["surface_builder"]=partial(build,style)
    with np.load(src[3]/"head/open-probes.npz",allow_pickle=False) as probes:
        surf,pivot,details,extra=transfer(b,h,probes)
    path=folder/(key+".glb")
    emit(path,key,surf,pivot,CREDIT+" Multiview fit on a registered M1 head and body.",extra)
    world=deepcopy(src[4])
    if trial:
        world["shots"]=[s for s in world["shots"] if s["name"] in FIT]
    atom(exe,folder,key,world)
    call(exe,folder,"validate",key+".age3d.at")
    report=capture(exe,folder/(key+".age3d.at"),folder/key)
    if len(report["shots"])!=len(world["shots"]):
        raise ValueError("Missing frame")
    details.update(variant=style,anthropometry=checks,head_mm=head_dimensions(h["v"]),
                   height_mm=checks["height_after_mm"],sha256=digest(path),glb_bytes=path.stat().st_size)
    return details


def scale_params(params,damping):
    result=deepcopy(params)
    for section,name in (("body","coefficients"),("body","pose"),("head","coefficients_mm")):
        if name in result[section]:
            result[section][name]={k:x*damping for k,x in params[section][name].items()}
        result[section]["damping"]=damping
    return result


def fit_one(root,key,layout,exe,trial_folder):
    src=neutral(root,key)
    goal=references(root,layout,key,FIT)
    before=renders(root/"before",key,FIT)
    cameras={s["name"]:s for s in src[4]["shots"] if s["name"] in FIT}
    def body_obs(x):
        return {v:x[v]["features"] for v in ("front","side")}
    raw=dict(head=fit_face(key,src[1],before,goal,cameras),
             body=fit_body(key,body_obs(before),body_obs(goal)))
    history=[]
    regions=("head","body")
    best={r:objective(goal,before,before,r) for r in regions}
    if any(i is None for i in best.values()):
        raise ValueError("Insufficient paired baseline observations for "+key)
    final=scale_params(raw,0.)
    history.append(dict(damping=0,scores=best.copy()))
    for damping in (1.,.5,.25):
        if damping==.25 and len([r for r in history if "scores" in r])>=3:
            break
        candidate=scale_params(raw,damping)
        try:
            deformed(key,src,candidate)
        except ValueError as e:
            history.append(dict(damping=damping,rejected=str(e)))
            continue
        out=trial_folder/str(damping)
        stage(root,out)
        render(root,key,src,candidate,out,exe,True)
        obs=renders(out,key,FIT)
        scores={r:objective(goal,before,obs,r) for r in regions}
        history.append(dict(damping=damping,scores=scores,observations=obs))
        for r in regions:
            if scores[r] is not None and scores[r]<best[r]-1e-5:
                best[r]=scores[r]
                final[r]=candidate[r]
    # Combining two accepted sections must also preserve the volume budget.
    deformed(key,src,final)
    recipe=dict(version=1,actor=key,source_settings_sha256=digest(SETTINGS),
                source_mesh_sha256=digest(root.parent/"revision2"/(key+".glb")),**final)
    audit=dict(actor=key,goal=goal,before=before,trials=history)
    print(key,"used",final["head"]["damping"],final["body"]["damping"],"fit",
          {r:round(x,4) for r,x in best.items()},flush=True)
    return recipe,audit


def solve(root,manifest,exe):
    if any(p.name!="refs" for p in root.iterdir()):
        raise ValueError("Use a fresh output directory containing only refs/ for solve")
    layout=slots(root,manifest)
    if set(layout["people"])!=set(ALL):
        raise ValueError("Expected all eight cases")
    setup(root,exe)
    config=root/"controls"
    config.mkdir(exist_ok=True)
    audit=root/"observations"
    audit.mkdir(exist_ok=True)
    stage(root,root/"trials")
    for key in ALL:
        dest=config/(key+".at")
        recipe,data=fit_one(root,key,layout,exe,root/"trials")
        write_json(audit/(key+".json"),data)
        write_json(dest,recipe)
    # Freeze the complete set before evaluating any withheld angle.
    write_json(root/"frozen.json",dict(layout=layout,renderer_sha256=digest(exe),
               presets={key:digest(config/(key+".at")) for key in ALL}))


def replay(root,config,exe):
    """Reconstruct all shapes from parameter files and the original neutral assets."""
    if (root/"metadata.json").exists() or any((root/(key+".glb")).exists() for key in ALL):
        raise ValueError("Use a fresh replay directory to preserve the existing bake")
    if config["renderer_sha256"]!=digest(exe):
        raise ValueError("Renderer changed since solve")
    stage(root,root)
    report=dict(people={},settings_sha256=digest(SETTINGS),tool_sha256=digest(exe),ssaa=2)
    for key in ALL:
        path=root/"controls"/(key+".at")
        control=read_json(path)
        if (digest(path)!=config["presets"][key] or control["actor"]!=key or control["version"]!=1
                or control["source_settings_sha256"]!=digest(SETTINGS) or
                control["source_mesh_sha256"]!=digest(root.parent/"revision2"/(key+".glb"))):
            raise ValueError("Stale or mismatched parameters "+key)
        details=render(root,key,neutral(root,key),control,root,exe)
        report["people"][key]=details
        write_json(root/(key+"-metrics.json"),details)
        print("AGE",key,"18 shots",flush=True)
    for group in ("adults","ages"):
        world=read_json(root.parent/"revision2"/(group+".json"))
        atom(exe,root,group,world)
        capture(exe,root/(group+".age3d.at"),root/group)
    write_json(root/"metadata.json",report)
    (root/"CREDITS.md").write_text(CREDITS+"\n\nOffline shape fitting using local landmark and silhouette measurements. "
        "AI-generated references are comparison material. MediaPipe runtime and Face Landmarker model are not in the game assets.\n",
        encoding="utf8")


if __name__=="__main__":
    parser=argparse.ArgumentParser(description=__doc__)
    parser.add_argument("root",type=Path)
    parser.add_argument("phase",choices=("solve","replay","both"))
    parser.add_argument("--manifest",type=Path,default=MANIFEST)
    parser.add_argument("--exe",type=Path,default=AGE)
    q=parser.parse_args()
    folder=q.root.resolve()
    if q.phase!="replay":
        solve(folder,q.manifest,q.exe.resolve())
    if q.phase!="solve":
        replay(folder,read_json(folder/"frozen.json"),q.exe.resolve())

"""Fit, ablate and deterministically rebuild the two AGE V2 nose studies."""
from argparse import ArgumentParser
from hashlib import sha256
from pathlib import Path
from statistics import fmean
import shutil

import numpy as np
from scipy.optimize import lsq_linear

from bake import AGE, atom, call, write_json
from mv_measure import digest, read_json, rgb
from nose_contours import describe, compare
from nose_fit import CALIBRATE, FEATURES, observed, reference
from nose_scan import CREDIT, LICENSE, PAGE, ZIP_SHA, PLY_SHA, orient, read_scan
from nose_soft import BOUNDS, Model
from nose_views import CENTRES, render, world
from verify import require
from verify_nose import inspect_mesh

PRIOR=Path(__file__).with_name("nose_soft.at")


def provenance(root,key,exe):
    previous=root.parent/"nose-v1"
    old=read_json(previous/"controls"/(key+".at"))
    require(old["glb_sha256"]==digest(root/"before"/(key+".glb"))==digest(previous/"after"/(key+".glb")),
            "V1 model mismatch")
    require(old["reference_sha256"]==digest(root/"refs"/(key+".png"))==digest(previous/"refs"/(key+".png")),
            "Changed comparison plate")
    for v in CALIBRATE:
        require(digest(root/"before"/key/(v+".png"))==digest(previous/"after"/key/(v+".png")),
                "Baseline camera mismatch "+v)
    return dict(source_sha256=old["glb_sha256"],reference_sha256=old["reference_sha256"],
                input_sha256=digest(previous/"controls"/(key+".at")),renderer_sha256=digest(exe),
                prior_sha256=digest(PRIOR),scene_sha256=digest(root/"before"/(key+".age3d.at")),
                scan_sha256=ZIP_SHA,ply_sha256=PLY_SHA)


def residuals(folder,key,goal,targets):
    obs=observed(folder,key,CALIBRATE)
    out={}
    vector=[]
    for view in CALIBRATE:
        require(goal[view]["ok"] and obs[view]["ok"],"No measurements for "+view)
        c=describe(rgb(folder/key/(view+".png")),view)
        q=compare(targets[view],c)
        require(q["ok"],"Contour failure on "+view+" "+q["reason"])
        diff=np.array([100*(obs[view]["features"][k]-goal[view]["features"][k])
                       for k in FEATURES[view]])
        out[view]=dict(ratio=fmean(abs(diff)),curve=100*q["error"],turn=q.get("curvature_deg",0.),
                       threshold=100*q["threshold_mae"],stability=q["stability"],
                       asymmetry=100*q.get("asymmetry",0.))
        shape=(np.array(c["curve"])-np.array(targets[view]["curve"])).ravel()
        vector.extend([diff/np.sqrt(len(diff)),180*shape/np.sqrt(len(shape))])
        if view=="profile":
            turns=np.array(c["turns_deg"])-targets[view]["turns_deg"]
            vector.append(.4*turns/np.sqrt(len(turns)))
    return out,np.concatenate(vector)


def measure(folder,key,goal,targets):
    return residuals(folder,key,goal,targets)[0]


def loss(errors,before):
    return fmean(view_loss(errors[v],before[v]) for v in CALIBRATE)


def view_loss(e,old):
    return (e["ratio"]+1.8*e["curve"]+.4*e["turn"]+
            .65*max(0.,e["ratio"]-old["ratio"])+1.2*max(0.,e["curve"]-old["curve"]))


def trial_run(root,model,params,folder,exe,goal):
    key=model.key
    data=model.build(params)
    folder.mkdir(exist_ok=False,parents=True)
    glb=folder/(key+".glb")
    glb.write_bytes(data)
    scene=world(root.parent/"multiview",key)
    scene["shots"]=[s for s in scene["shots"] if s["name"] in CALIBRATE]
    shutil.copyfile(root/"stage.age3d.at",folder/"stage.age3d.at")
    atom(exe,folder,key,scene)
    try:
        rep=call(exe,folder,"check",key+".age3d.at",folder/key,"--ssaa",2)
    except RuntimeError:
        # An interrupted renderer can leave a pending report. Keep the
        # failed capture and retry once, never reuse an incomplete frame.
        out=folder/key
        if not (out/"report.json").is_file() or read_json(out/"report.json").get("status")!="pending":
            raise
        out.rename(folder/(key+"-interrupted"))
        print("retrying interrupted trial",key,folder.name,flush=True)
        rep=call(exe,folder,"check",key+".age3d.at",out,"--ssaa",2)
    require(rep["passed"] and tuple(s["name"] for s in rep["shots"])==CALIBRATE,"AGE trial failed")
    errors,vector=residuals(folder,key,goal,model.target)
    return dict(trial=folder.name,parameters=params,glb_sha256=digest(glb),errors=errors),vector


def proposal(samples,step):
    """Damped secant update in the span of renderer-observed perturbations."""
    best=min(samples,key=lambda s:s[0]["score"])
    others=[s for s in samples if s is not best]
    base=best[0]["parameters"]
    A=np.column_stack([e-best[1] for _,e in others])
    b=-best[1]
    # Keep trial combinations near observed parameters even if two of the
    # projections carry almost exactly the same residual.
    n=len(others)
    weights=lsq_linear(np.vstack([A,.85*np.eye(n)]),np.r_[b,np.zeros(n)],bounds=(-.8,.8)).x
    result={}
    for k,(a,z) in BOUNDS.items():
        change=sum(w*(d["parameters"][k]-base[k]) for w,(d,_) in zip(weights,others))
        if k in ("scan","tissue","curvature","asymmetry"):
            a=max(a,.35)
        result[k]=round(float(np.clip(base[k]+step*change,a,z)),7)
    return result


def solve(root,key,exe,source):
    target=root/"controls"/(key+".at")
    directory=root/"trials"/key
    if target.exists() or directory.exists():
        raise FileExistsError("Use a fresh experiment")
    info=provenance(root,key,exe)
    model=Model(root,key,source)
    require(model.build(dict.fromkeys(BOUNDS,0.))==(root/"before"/(key+".glb")).read_bytes(),
            "Non-identity zero pose")
    goal=reference(root,key)
    before=measure(root/"before",key,goal,model.target)
    prior=read_json(PRIOR)
    samples=[]
    attempts=[]
    def evaluate(params):
        tag=f"{len(attempts):02}"
        try:
            item,vector=trial_run(root,model,params,directory/tag,exe,goal)
            item["score"]=loss(item["errors"],before)
            samples.append((item,vector))
            attempts.append(item)
            print(key,tag,round(item["score"],3),
                  [(round(e["ratio"],2),round(e["curve"],2)) for e in item["errors"].values()],flush=True)
        except ValueError as e:
            attempts.append(dict(trial=tag,rejected=str(e),parameters=params))
            print(key,tag,"rejected",e,flush=True)
    for offset in [{},*prior["offsets"]]:
        evaluate({k:round(v+offset.get(k,0.),7) for k,v in prior["centre"].items()})
    require(len(samples)>=2,"Insufficient valid renders")
    for step in prior["steps"]:
        evaluate(proposal(samples,step))
    # A global step can trade profile accuracy for the two opening views.
    # Re-test the two sagittal controls separately, then try rolling the rim
    # by a fraction of the remaining frontal tilt. Re-render all four views.
    def best():
        return min(samples,key=lambda s:s[0]["score"])[0]
    side=min((d for d,_ in samples),
             key=lambda d:view_loss(d["errors"]["profile"],before["profile"]))
    params=dict(best()["parameters"])
    for name in ("curvature","under_tip"):
        params[name]=side["parameters"][name]
    if params!=best()["parameters"]:
        evaluate(params)
    joint=best()
    front=observed(directory/joint["trial"],key,["front"])["front"]["features"]
    target_front=goal["front"]["features"]
    angles=[front[n]-target_front[n] for n in ("tilt_l","tilt_r") if n in front and n in target_front]
    if angles:
        for fraction in (.35,.75):
            params=joint["parameters"].copy()
            change=fraction*np.radians(fmean(angles))*4.
            params["roll"]=round(float(np.clip(params["roll"]+change,*BOUNDS["roll"])),7)
            if params!=joint["parameters"]:
                evaluate(params)
    # Verify the best candidates in ascending loss order. A failed mesh
    # cannot be selected, irrespective of its apparent image quality.
    for candidate,_ in sorted(samples,key=lambda p:p[0]["score"]):
        try:
            inspect_mesh(directory/candidate["trial"]/(key+".glb"))
            break
        except ValueError as error:
            candidate["rejected"]=str(error)
            candidate.pop("score")
    else:
        raise ValueError("No valid meshes")
    params=candidate["parameters"]
    without=dict(params,scan=0.)
    off,_=trial_run(root,model,without,directory/"without_scan",exe,goal)
    inspect_mesh(directory/"without_scan"/(key+".glb"))
    require(off["glb_sha256"]!=candidate["glb_sha256"],"Ineffective scan transfer")
    delta=model.displacement(params)
    distance=np.linalg.norm(delta-model.displacement(without),axis=1)
    active=model.exterior>.15
    stats=dict(exterior_rows=int(active.sum()),rms_mm=float(np.sqrt(np.mean(distance[active]**2))),
               max_mm=float(distance.max()),over_001mm=int((distance>.01).sum()),
               max_total_mm=float(np.linalg.norm(delta,axis=1).max()))
    require(stats["over_001mm"]>100,"Scan did not reach the final chart")
    write_json(directory/"search.json",dict(before=before,attempts=attempts,winner=candidate["trial"],
                                             without_scan=off))
    target.parent.mkdir(exist_ok=True)
    write_json(target,dict(version=2,actor=key,**info,parameters=params,trial=candidate["trial"],
                           glb_sha256=candidate["glb_sha256"]))
    print("selected",key,candidate["trial"],stats,flush=True)
    return dict(**model.summary,applied_scan=stats,without_scan=off["errors"],
                trial=candidate["trial"],with_scan=candidate["errors"],
                scan_off_sha256=off["glb_sha256"],control_sha256=digest(target))


def replay(root,key,exe,source,controls):
    rec=read_json(controls/(key+".at"))
    require(rec["actor"]==key and rec["version"]==2 and
            all(rec[k]==v for k,v in provenance(root,key,exe).items()),"Changed fit inputs")
    glb=Model(root,key,source).build(rec["parameters"])
    require(sha256(glb).hexdigest()==rec["glb_sha256"],"GLB replay drift")
    (root/"after").mkdir(exist_ok=True)
    with (root/"after"/(key+".glb")).open("xb") as f:
        f.write(glb)
    result=render(root,key,"after",exe)
    print(key,"replayed",result["backend"],result["adapter"],len(result["shots"]),flush=True)


def notices(root):
    previous=(root.parent/"nose-v1"/"CREDITS.md").read_text(encoding="utf8")
    note=("# AGE Human M1 · Nasal study V2\n\n"+CREDIT+"\n\n"
          "Both actors use local surface relief from one male structured-light scan. "
          "The source PLY, photographic textures and fitting tools are not part of this review bundle. "
          "The distribution's license.txt specifies Creative Commons Attribution 3.0 Unported. "
          "The current Artec model page lists Attribution 4.0, https://creativecommons.org/licenses/by/4.0/ . "
          "Credit and modification notices are retained for both. No endorsement is implied.\n\n"
          "The rendered models use the same V1 topology, skinning and morph position deltas, "
          "with regionally fitted nostril rims, profile, tissue relief and shading normals. "
          "See CREDITS.md for inherited source credits.\n")
    with (root/"NOTICES.md").open("x",encoding="utf8") as f:
        f.write(note)
    with (root/"CREDITS.md").open("x",encoding="utf8") as f:
        f.write(previous+"\n"+note)


if __name__=="__main__":
    cli=ArgumentParser(description=__doc__)
    cli.add_argument("root",type=Path)
    cli.add_argument("phase",choices=["solve","replay","both"])
    cli.add_argument("--exe",type=Path,default=AGE)
    cli.add_argument("--scan",type=Path)
    cli.add_argument("--controls",type=Path,help="Frozen controls for a new replay")
    args=cli.parse_args()
    root=args.root.resolve()
    exe=args.exe.resolve()
    source=orient(*read_scan(args.scan or root.parent/"nose-scans"/"face-ply.zip"))
    if args.phase!="replay":
        if args.controls:
            cli.error("--controls requires replay")
        people={key:solve(root,key,exe,source) for key in CENTRES}
        write_json(root/"transfer.json",dict(version=2,source=PAGE,license=LICENSE,credit=CREDIT,people=people))
    if args.phase!="solve":
        for key in CENTRES:
            replay(root,key,exe,source,args.controls or root/"controls")
        notices(root)

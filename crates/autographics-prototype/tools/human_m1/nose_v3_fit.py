"""Render-in-the-loop calibration of adult V3 subjects with anatomical and PCA controls."""
from argparse import ArgumentParser
from hashlib import sha256
from pathlib import Path
from statistics import fmean

import numpy as np
from scipy.optimize import lsq_linear

from bake import AGE,write_json
from mv_measure import read_json,digest
from nose_fit import reference, observed, CALIBRATE
from nose_soft import contours
from nose_soft_fit import trial_run, measure
from nose_shape3 import Nasal
from nose_views import CENTRES, render
from verify import require
from verify_nose import inspect_mesh

PRIOR=Path(__file__).with_name("nose_v3.at")


class Subject(Nasal):
    def __init__(self,root,key):
        super().__init__(root,key)
        self.target,self.baseline=contours(root,key)
        self.prior=read_json(PRIOR)
        self.goal=reference(root,key)
        self.skin_strength=self.prior["skin"]

    def build(self,c):
        return self.make(c,self.skin_strength)


def physical(geom):
    return geom["edge_mean_mm"],geom["projected"]["profile"]["visible_mm2"]


def score(errors,geometry,base):
    width,exposed=physical(geometry)
    width0,area0=physical(base)
    # The camera observes the sealed lining, not the true internal airway.
    # Require a thicker lip and increased side exposure. The targets are
    # engineering margins chosen for this inspection, not medical criteria.
    miss=max(0.,width0+.16-width)*7.+max(0.,area0+1.25-exposed)*.75
    return fmean(e["ratio"]+1.6*e["curve"]+.35*e["turn"] for e in errors.values())+miss


def update(samples,model,gain):
    best=min(samples,key=lambda pair:pair[0]["score"])
    others=[pair for pair in samples if pair is not best]
    A=np.column_stack([vec-best[1] for item,vec in others])
    s=len(others)
    q=lsq_linear(np.vstack([A,.64*np.eye(s)]),np.r_[-best[1],np.zeros(s)],bounds=(-.71,.71))
    require(q.success,"Secant solve failed")
    c=best[0]["parameters"]
    return model.clamp({k:x+gain*sum(a*(it["parameters"][k]-x)
                      for a,(it,_) in zip(q.x,others)) for k,x in c.items()})


def provenance(model,exe):
    key,root=model.key,model.root
    previous=root.parent/"nose-v2"
    old=read_json(previous/"controls"/(key+".at"))
    require(old["glb_sha256"]==sha256(model.original).hexdigest()==digest(previous/"after"/(key+".glb")),
            "Baseline GLB changed")
    require(old["reference_sha256"]==digest(root/"refs"/(key+".png")),"Plate changed")
    for path in (previous/"after"/key).glob("*.png"):
        require(digest(path)==digest(root/"before"/key/path.name),"Baseline frame changed")
    return dict(version=3,actor=key,source_sha256=old["glb_sha256"],reference_sha256=old["reference_sha256"],
                scene_sha256=digest(root/"before"/(key+".age3d.at")),renderer_sha256=digest(exe),
                prior_sha256=digest(PRIOR),basis_sha256=digest(root/"basis"/(key+".npz")),
                chart_sha256=model.chart_sha256,skin=model.skin_strength)


def solve(root,key,exe,seed_path=None):
    destination=root/"trials"/key
    destination.mkdir(parents=True,exist_ok=False)
    model=Subject(root,key)
    prior=model.prior
    original=provenance(model,exe)
    initial=measure(root/"before",key,model.goal,model.target)
    base=model.geometry(np.zeros_like(model.p))
    samples,attempts=[],[]
    def run(c):
        tag=f"{len(attempts):02}"
        try:
            d=model.displacement(c)
            geom=model.geometry(d,("profile",))
            item,err=trial_run(root,model,c,destination/tag,exe,model.goal)
            width,exposed=physical(geom)
            orig_width,orig_exposed=physical(base)
            require(width>orig_width+.065 and exposed>orig_exposed+.06,"Thickness or side opening")
            item.update(score=score(item["errors"],geom,base),geometry=geom)
            # Frontal tilt has a lower weight due to its threshold sensitivity.
            f=observed(destination/tag,key,["front"])["front"]["features"]
            g=model.goal["front"]["features"]
            tilt=[.075*(f.get(k,g[k])-g[k]) for k in ("tilt_l","tilt_r")]
            residual=np.r_[err,tilt,(width-orig_width-.187)*7.,(exposed-orig_exposed-1.42)*1.25]
            samples.append((item,residual))
            attempts.append(item)
            print(key,tag,round(item["score"],3),round(exposed,2),
                  [(round(v["ratio"],2),round(v["curve"],2)) for v in item["errors"].values()],flush=True)
        except ValueError as e:
            attempts.append(dict(trial=tag,rejected=str(e),parameters=c))
            print(key,tag,"excluded",e,flush=True)
    if seed_path is None:
        center=model.parameters(**prior["common"])
        probes=prior["probes"]
    else:
        seed_record=read_json(seed_path/(key+".at"))
        require(all(seed_record[k]==v for k,v in original.items()),"Incompatible local seed")
        center=seed_record["parameters"]
        original["seed_parameters"]=center
        probes=[dict(vault=.13,arch=-.17,spread=.055,twist=-.12),
                dict(arch=-.27,slope=.11,vault=.18,sill=.20),
                dict(vault=.14,size=-.012,aspect=.012),
                dict(vault=-.11,spread=.08,sill=.28),
                dict(graft=-.20,sulcus=-.14,edge=-.11,arch=.09),
                dict(twist=-.21,slope=.22,aspect=-.016),
                dict(slope=-.17,spread=-.05,size=-.009,arch=.22,twist=-.13),
                dict(ala=-.14,edge=.08,size=.029,spread=.11),
                dict(crest=-.09,tip=-.04,drop=.08,philtrum=-.07),
                dict(roundness=-.07,column=-.06,philtrum=.10,bridge=.09)]
    for changes in [{},*probes]:
        run(model.clamp({k:v+changes.get(k,0.) for k,v in center.items()}))
    require(samples,"No usable calibrated samples")
    seed=min(samples,key=lambda pair:pair[0]["score"])[0]["parameters"]
    if seed_path is None:
        for k in model.axes:
            if k.startswith("pc"):
                run(dict(seed,**{k:prior["sigma"]}))
    for gain in prior["steps"]:
        run(update(samples,model,gain))
    for item,_ in sorted(samples,key=lambda pair:pair[0]["score"]):
        try:
            inspect_mesh(destination/item["trial"]/(key+".glb"))
            break
        except ValueError as failure:
            item["rejected"]=str(failure)
            item.pop("score")
    else:
        raise ValueError("All candidate meshes invalid")
    c=item["parameters"]
    print(key,"selected",item["trial"],c,flush=True)
    write_json(destination/"search.json",dict(attempts=attempts,winner=item["trial"],before=initial))
    (root/"controls").mkdir(exist_ok=True)
    write_json(root/"controls"/(key+".at"),dict(**original,parameters=c,trial=item["trial"],
                                               glb_sha256=item["glb_sha256"]))


def ablate(root,key,exe):
    model=Subject(root,key)
    rec=read_json(root/"controls"/(key+".at"))
    c=rec["parameters"]
    dest=root/"trials"/key
    no_stats={k:(0. if k=="mean" or k.startswith("pc") else v) for k,v in c.items()}
    delta=model.displacement(c)
    net=np.linalg.norm(delta-model.displacement(no_stats),axis=1)
    ab=dict(before=model.geometry(np.zeros_like(delta)),after=model.geometry(delta),
            basis_rms_mm=float(np.mean(net[model.exterior>.15]**2)**.5),
            basis_peak_mm=float(net.max()),peak_mm=float(np.linalg.norm(delta,axis=1).max()))
    for name,recipe in [("without_pca",no_stats),("skin_only",model.parameters())]:
        trial,_=trial_run(root,model,recipe,dest/name,exe,model.goal)
        ab[name]=trial["errors"]
        ab[name+"_sha256"]=trial["glb_sha256"]
        inspect_mesh(dest/name/(key+".glb"))
    write_json(dest/"ablation.json",ab)


def replay(root,key,exe,controls):
    model=Subject(root,key)
    rec=read_json(controls/(key+".at"))
    require(all(rec[k]==v for k,v in provenance(model,exe).items()),"Changed studio or chart")
    data=model.build(rec["parameters"])
    require(sha256(data).hexdigest()==rec["glb_sha256"],"Replay drift")
    (root/"after").mkdir(exist_ok=True)
    path=root/"after"/(key+".glb")
    if not path.exists():
        with path.open("xb") as f:
            f.write(data)
    require(path.read_bytes()==data,"Existing file differs")
    result=render(root,key,"after",exe)
    print(key,"replayed",len(result["shots"]),flush=True)


if __name__=="__main__":
    parser=ArgumentParser(description=__doc__)
    parser.add_argument("root",type=Path)
    parser.add_argument("phase",choices=("all","solve","ablate","replay","polish"))
    parser.add_argument("--exe",type=Path,default=AGE)
    parser.add_argument("--key",choices=tuple(CENTRES))
    parser.add_argument("--controls",type=Path)
    args=parser.parse_args()
    root,exe=args.root.resolve(),args.exe.resolve()
    if args.phase=="polish" and not args.controls:
        parser.error("Provide phase-one controls with --controls")
    for who in [args.key] if args.key else CENTRES:
        if args.phase in ("solve","all"):
            solve(root,who,exe)
        if args.phase=="polish":
            solve(root,who,exe,args.controls)
        if args.phase in ("replay","all","polish"):
            replay(root,who,exe,args.controls if args.phase=="replay" and args.controls else root/"controls")
        if args.phase in ("ablate","all","polish"):
            ablate(root,who,exe)

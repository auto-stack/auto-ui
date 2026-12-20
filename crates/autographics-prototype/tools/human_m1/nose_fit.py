"""AGE nose study. Calibrate shape on an artist prior, freeze and replay via HM08."""
import argparse
from functools import partial
from pathlib import Path
import shutil
from statistics import fmean

import numpy as np

from bake import AGE, atom, call, write_json
from gltf import emit
from multiview import neutral, deformed
from mv_measure import digest, read_json, rgb
from nose_measure import measure, VIEWS
from nose_topology import LIMITS, validate
from nose_views import CENTRES, render, world
from outfit import build
from revision import CREDIT
from transfer import transfer
from verify_nose import inspect_mesh

PRIOR = Path(__file__).with_name("nose.at")
CALIBRATE = ("front","profile","low","base")
FEATURES = dict.fromkeys(("front","low","base"), ("width","height","gap"))
FEATURES["profile"] = ("projection","bridge","underside")
CREDIT_LINE = " AGE nasal study v1. HM08 rim, enclosed vestibule, shape and local shading changes."


def box(view):
    i=VIEWS.index(view)
    x,y=i%3*512,i//3*512
    return [x,y,x+512,y+512]


def reference(root,key):
    pixels=rgb(root/"refs"/(key+".png"))
    if pixels.shape!=(1024,1536,3):
        raise ValueError("Expected a 3 by 2 plate with 512px square slots")
    result={}
    for view in VIEWS:
        x,y,r,b=box(view)
        result[view]=measure(pixels[y:b,x:r],view)
    return result


def observed(directory,key,views):
    return {v:measure(rgb(directory/key/(v+".png")),v) for v in views}


def score(goal,trial):
    terms=[]
    for v in CALIBRATE:
        if not goal[v]["ok"] or not trial[v]["ok"]:
            return None
        terms.append(fmean(abs(goal[v]["features"][f]-trial[v]["features"][f]) for f in FEATURES[v]))
    return fmean(terms)


def proposal(prior,goal,actual,gain):
    """A bounded, regularized local step, verified with the actual renderer.

    Distinct camera ratios do not determine physical size uniquely. Vary the
    aperture shape and the profile relative to the actor's existing scale.
    """
    def error(v,k):
        return goal[v]["features"][k]-actual[v]["features"][k]
    wide=fmean(error(v,"width")-error(v,"gap") for v in ("low","base"))*.5
    length=error("base","height")
    pitch=error("front","height")-.40*length
    distance=error("profile","projection")
    bridge=error("profile","bridge")
    step={"half_width":6.2*wide, "half_length":5.*length,
          "spacing":-1.6*wide, "pitch_ratio":1.55*pitch,
          "vault":4.*(error("front","width")-wide)*-1.,
          "tip_projection":6.*distance,"bridge":3.*distance-8.*bridge,
          "tip_rise":-2.8*distance,"subnasale":-2.5*distance}
    change=dict(prior)
    for k,d in step.items():
        lo,hi=LIMITS[k]
        change[k]=round(float(np.clip(prior[k]+gain*np.clip(d,-.24*(hi-lo),.24*(hi-lo)),lo,hi)),6)
    validate(change)
    return change


def model(source,key):
    frozen=read_json(source/"frozen.json")
    rec=source/"controls"/(key+".at")
    if digest(rec)!=frozen["presets"][key]:
        raise ValueError("Changed M1 controls")
    src=neutral(source,key)
    b,h,style,_=deformed(key,src,read_json(rec))
    if style["age"]!=22 or key not in CENTRES:
        raise ValueError("Only registered F1 and M1 adult meshes are supported")
    return b,h,style,src[3]/"head/open-probes.npz"


def bake(dst,key,inputs,control):
    """Construct a new surface without modifying the baseline or the registered rig."""
    validate(control)
    dst.mkdir(parents=True,exist_ok=True)
    b,h,style,probe=inputs
    head=dict(h,surface_builder=partial(build,dict(style,nasal=control)))
    with np.load(probe,allow_pickle=False) as probes:
        surf,pivot,info,extra=transfer(b,head,probes)
    if info["coincident_max_delta"]>1.e-6:
        raise ValueError("Noncoincident UV copies")
    path=dst/(key+".glb")
    emit(path,key,surf,pivot,CREDIT+CREDIT_LINE,extra)
    return inspect_mesh(path)


def candidate(root,key,inputs,c,folder,exe):
    summary=bake(folder,key,inputs,c)
    source=root.parent/"multiview"
    scene=world(source,key)
    scene["shots"]=[s for s in scene["shots"] if s["name"] in CALIBRATE]
    shutil.copyfile(source/"stage.age3d.at",folder/"stage.age3d.at")
    atom(exe,folder,key,scene)
    rep=call(exe,folder,"check",key+".age3d.at",(folder/key).resolve(),"--ssaa",2)
    if not rep["passed"]:
        raise ValueError("AGE trial inspection failure")
    obs=observed(folder,key,CALIBRATE)
    return summary["sha256"],obs


def provenance(root,key,exe):
    source=root.parent/"multiview"
    old=source/(key+".glb")
    if digest(old)!=digest(root/"before"/old.name):
        raise ValueError("Not the paired baseline")
    return dict(version=1,actor=key,source_sha256=digest(old),
                input_sha256=digest(source/"controls"/(key+".at")),
                renderer_sha256=digest(exe),scene_sha256=digest(root/"before"/(key+".age3d.at")))


def solve(root,key,exe,prior):
    target=root/"controls"/(key+".at")
    directory=root/"fit"/key
    if target.exists() or directory.exists():
        raise FileExistsError("Use a fresh experiment for a new fit")
    target.parent.mkdir(exist_ok=True)
    settings=read_json(prior)
    if settings["version"]!=1:
        raise ValueError("Incompatible prior")
    params=settings["subjects"][key]
    goal=reference(root,key)
    if not all(goal[v]["ok"] for v in CALIBRATE):
        raise ValueError("Unreliable reference feature")
    inputs=model(root.parent/"multiview",key)
    log=[]
    best=None
    for gain in (0.,1.,.5):
        try:
            c=params if not gain else proposal(params,goal,initial,gain)
            sha,obs=candidate(root,key,inputs,c,directory/str(gain),exe)
            value=score(goal,obs)
            if value is None:
                raise ValueError("Incomplete paired measurements")
        except ValueError as e:
            if not gain:
                raise
            log.append(dict(gain=gain,rejected=str(e)))
            print(key,gain,str(e),flush=True)
            continue
        if not gain:
            initial=obs
        log.append(dict(gain=gain,parameters=c,score=value,measurements=obs,glb_sha256=sha))
        if best is None or value<best["score"]:
            best=log[-1]
        print(key,gain,round(value,5),flush=True)
    write_json(directory/"search.json",dict(reference=goal,attempts=log))
    write_json(target,dict(**provenance(root,key,exe),prior_sha256=digest(prior),
                 reference_sha256=digest(root/"refs"/(key+".png")),
                 parameters=best["parameters"],gain=best["gain"],glb_sha256=best["glb_sha256"]))


def replay(root,key,exe,controls):
    rec=read_json(controls/(key+".at"))
    if any(rec[k]!=v for k,v in provenance(root,key,exe).items()):
        raise ValueError("Changed tool, base actor, or studio")
    info=bake(root/"after",key,model(root.parent/"multiview",key),rec["parameters"])
    if info["sha256"]!=rec["glb_sha256"]:
        raise ValueError("Frozen parameters did not reproduce the selected mesh")
    render(root,key,"after",exe)
    print(key,"reconstructed and rendered",info["vertices"],"vertices",flush=True)


if __name__=="__main__":
    cli=argparse.ArgumentParser(description=__doc__)
    cli.add_argument("root",type=Path)
    cli.add_argument("phase",choices=["solve","replay","both"])
    cli.add_argument("--exe",type=Path,default=AGE)
    cli.add_argument("--prior",type=Path,default=PRIOR)
    cli.add_argument("--controls",type=Path,help="Existing frozen controls for replay")
    cli.add_argument("--key",choices=tuple(CENTRES))
    args=cli.parse_args()
    folder=args.root.resolve()
    exe=args.exe.resolve()
    keys=[args.key] if args.key else CENTRES
    if args.phase!="replay":
        if args.controls:
            cli.error("--controls requires replay")
        for actor in keys:
            solve(folder,actor,exe,args.prior)
    if args.phase!="solve":
        for actor in keys:
            replay(folder,actor,exe,args.controls or folder/"controls")
        source=folder.parent/"multiview"/"CREDITS.md"
        (folder/"CREDITS.md").write_text(source.read_text(encoding="utf8")+"\n"+CREDIT_LINE+"\n",encoding="utf8")

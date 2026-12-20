"""V6 paired V5 baselines and fixed four-frame midface performance rig."""
from argparse import ArgumentParser
from pathlib import Path
import shutil

import numpy as np

from bake import AGE,atom,call,shot,write_json
from mv_measure import digest,read_json
from nose_fine import SPEC
from nose_studies import capture
from nose_v5_base import KEYS
from nose_views import CENTRES,VIEWS,world,render
from verify import require

MOTION={"rest":0.,"smile":3.,"open":1.8,"turn":1.2}


def pair(root,key,after=False):
    adult=key in CENTRES
    actor=key if adult else read_json(SPEC)[key]["actor"]
    phase="after" if after else "before"
    return actor,root/(phase if adult else ("studies/param" if after else "studies/detail"))


def copy(a,b):
    if not b.exists():
        b.parent.mkdir(exist_ok=True,parents=True)
        shutil.copyfile(a,b)
    require(digest(a)==digest(b),"Changed file "+str(b))


def performance(root,key,after,exe):
    _,folder=pair(root,key,after)
    out=root/"motion"/folder.name
    for name in [key+".glb","stage.age3d.at"]:
        copy(folder/name,out/name)
    scene=world(root.parent/"multiview",key)
    centre=np.array(CENTRES[key])+[.011,-.014,0.]
    scene.update(width=1024,height=768,shots=[dict(shot(name,0,0,centre,.59,14.4,time),subjects=[key])
                  for name,time in MOTION.items()])
    if not (out/key/"report.json").exists():
        atom(exe,out,key,scene)
        report=call(exe,out,"check",key+".age3d.at",out/key,"--ssaa",2)
        require(report["passed"] and [s["name"] for s in report["shots"]]==list(MOTION),"Motion frame drift")
    require(read_json(out/(key+".json"))==scene,"Different camera")
    if after:
        require(digest(out/(key+".age3d.at"))==digest(out.parent/"before"/(key+".age3d.at")),"Motion rig drift")


def baseline(root,exe):
    old=root.parent/"nose-v5-final"
    frozen=read_json(old/"report.json")["files_sha256"]
    root.mkdir(exist_ok=True)
    record={}
    for key in KEYS:
        actor,before=pair(root,key)
        _,src=pair(old,key,True)
        ref=("refs/" if key in CENTRES else "studies/")+key+".png"
        glb=src/(key+".glb")
        for path in (glb,old/ref):
            require(digest(path)==frozen[path.relative_to(old).as_posix()],"Changed V5 source")
        copy(old/ref,root/ref)
        if not (before/key/"report.json").exists():
            if key in CENTRES:
                render(root,key,"before",exe,previous=old)
            else:
                capture(root,before,key,actor,glb.read_bytes(),exe)
        names=VIEWS if key in CENTRES else VIEWS[:6]
        images={v:digest(before/key/(v+".png")) for v in names}
        require(all(digest(src/key/(v+".png"))==images[v]==frozen[(src/key/(v+".png")).relative_to(old).as_posix()]
                    for v in names),"V5 baseline image drift")
        require(digest(glb)==digest(before/glb.name),"Baseline GLB drift")
        record[key]=dict(model=digest(glb),frames=images)
        if key in CENTRES:
            performance(root,key,False,exe)
        print(key,len(images),"V5 original shots identical",flush=True)
    dest=root/"baseline.json"
    if not dest.exists():
        write_json(dest,record)
    require(read_json(dest)==record,"Mismatched baseline")


if __name__=="__main__":
    cli=ArgumentParser(description=__doc__)
    cli.add_argument("root",type=Path)
    cli.add_argument("--exe",type=Path,default=AGE)
    args=cli.parse_args()
    baseline(args.root.resolve(),args.exe.resolve())

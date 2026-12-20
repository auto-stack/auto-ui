"""The full registered head, not just the original six nose angles."""
from argparse import ArgumentParser
from pathlib import Path

import numpy as np

from bake import AGE,call,atom,shot
from face_v6_views import pair,KEYS
from mv_measure import read_json,digest,rgb
from nose_views import CENTRES,world
from verify import require

ANGLES=dict(front=(0,0.),left=(45,0.),profile=(90,0.),smile=(0,3.),open=(0,1.8),blink=(0,2.4))
SIDE=1024


def scene(root,key):
    actor,_=pair(root,key)
    data=world(root.parent/"multiview",actor)
    centre=np.array(CENTRES[actor])+[0.,.035,-.064]
    views=[dict(shot(n,az,0,centre,1.35,11.8,time),subjects=[actor]) for n,(az,time) in ANGLES.items()]
    data.update(width=SIDE,height=SIDE,shots=views)
    data["entities"][1]["asset"]["source"]=key+".glb"
    return data


def capture(root,key,phase,exe,write=False):
    actor,base=pair(root,key,phase=="after")
    src=key+"_whole"
    dst=root/"whole"/phase/key
    rig=scene(root,key)
    if write and not (base/(src+".age3d.at")).is_file():
        atom(exe,base,src,rig)
    require(read_json(base/(src+".json"))==rig,"Whole camera drift")
    name=src+".age3d.at"
    require(digest(base/name)==digest(pair(root,key)[1]/name),"Paired face rig differs")
    if write and not (dst/"report.json").exists():
        call(exe,base,"check",name,dst,"--ssaa",2)
    report=read_json(dst/"report.json")
    live=call(exe,base,"validate",name)
    require(report["passed"] and live["passed"] and report["stats"]==live["stats"] and
            report["size"]==[SIDE]*2 and report["ssaa"]==2,"Bad portrait render")
    require([s["name"] for s in report["shots"]]==list(ANGLES),"Wrong pose set")
    files={}
    for shot_spec,test in zip(live["shots"],report["shots"]):
        n=test["name"]
        require(shot_spec["name"]==n and abs(shot_spec["time"]-ANGLES[n][1])<2.e-6 and
                not test["inspection"]["failures"] and test["subjects"][actor]>0,"Invalid head shot")
        path=dst/(n+".png")
        require(test["file"]==path.name and rgb(path).shape==(SIDE,SIDE,3),"Invalid frame")
        files[n]=digest(path)
    require((files["front"]==files["blink"])==(phase=="before"),"Blink not isolated at 2.4s")
    return dict(png=files,backend=report["backend"],adapter=report["adapter"],scene=digest(base/name))


if __name__=="__main__":
    cli=ArgumentParser(description=__doc__)
    cli.add_argument("root",type=Path)
    cli.add_argument("--exe",type=Path,default=AGE)
    cli.add_argument("--phase",choices=["before","after"],required=True)
    cli.add_argument("--keys",nargs="+",choices=KEYS,default=KEYS)
    args=cli.parse_args()
    for key in args.keys:
        print(key,capture(args.root.resolve(),key,args.phase,args.exe.resolve(),True)["adapter"],flush=True)

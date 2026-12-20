"""Bake the second, opt-in AGE M1 review without changing the first review."""
import argparse
from functools import partial
from hashlib import sha256
import json
from pathlib import Path
import shutil

import numpy as np

from bake import (AGE, WORK, NOTICE, OPEN_NOTICE, actor, atom, call, cameras,
                  preflight, scene, shot, stage, write_json)
from gltf import emit
from outfit import build
from review import ADULTS, AGES, VIEWS
from sculpt import RESEARCH, SETTINGS, sculpt
from transfer import transfer

ALL = ADULTS + AGES
CREDIT = NOTICE + OPEN_NOTICE + " Additional review shapes and garments in AGE M1 revision 1."
CREDITS = ("# AGE Human M1 · Review 2\n\n"+CREDIT+
           "\n\nFLAME 2023 Open © Max-Planck-Gesellschaft.\n\n"
           "https://github.com/naver/anny\n\nhttps://creativecommons.org/publicdomain/zero/1.0/\n\n"
           "https://github.com/callabledev/callable-lipsync/tree/08a9b3c6e31ee67f2362f2c4afc4666133f44c82/examples/browser/assets\n\n"
           "Synthetic test figures. No real person or original FLAME identity basis.\n\n"
           "Children use regional Beijing health survey averages. Older adult targets use "
           "the fifth national physical fitness survey. Target age and stature are approximate.\n"
           "AI-generated comparison plates are separate from all AGE renders.\n")


def views(h):
    frames=cameras(h,"transfer")
    for key,other in [("openprofile","profile"),("open45","oblique")]:
        ref=next(frame for frame in frames if frame["name"]==other)
        frames.append(dict(ref,name=key,time=1.8))
    if set(VIEWS)!={frame["name"] for frame in frames}:
        raise ValueError("Inconsistent review shots")
    return frames


def world(entries,team=False):
    options=scene(*entries,team=team)
    env=options["environment"]
    # The studio walls cast a diagonal directional shadow across the waist.
    # Use independent studio lights and no cloud occlusion for contour review.
    env.update(sun=[-.60,.61,.56],sun_energy=.08,exposure=.98,clouds=0.)
    env["lights"][0].update(position=[-1.65,3.0,1.85],energy=12.)
    env["lights"][1].update(position=[2.0,1.7,1.5],energy=2.25)
    env["lights"][2].update(position=[.98,2.80,-1.6],energy=9.0)
    if team:
        env["lights"][0].update(position=[-2.,4.2,3.5],energy=26.,distance=9.)
        env["lights"][1].update(position=[2.,3.4,3.4],energy=14.,distance=9.)
        env["lights"][2].update(position=[1.,3.6,-2.3],energy=17.,distance=7.)
    return options


def paths(key,age_root):
    if key in ADULTS:
        return WORK,RESEARCH/"cn-adults.at"
    if key in AGES:
        return age_root,RESEARCH/"age-cases.at"
    raise ValueError("Unknown sample")


def sample(key,age_root):
    root,ref=paths(key,age_root)
    preflight(root,[key],"transfer",reference=ref)
    source=json.loads(ref.read_text(encoding="utf8"))["cases"][key]
    with np.load(root/"body"/(key+".npz"),allow_pickle=False) as body, \
            np.load(root/"head"/(key+".npz"),allow_pickle=False) as head, \
            np.load(root/"head/open-probes.npz",allow_pickle=False) as probes:
        b,h,case,stats=sculpt(key,body,head,source)
        h["surface_builder"]=partial(build,case)
        surf,pivot,details,extra=transfer(b,h,probes)
        stats.update(details)
        label=("女" if case["sex"]=="female" else "男")+f' · {case["age"]} 岁'
        stats.update(label=label,fit_source_sha256=sha256(ref.read_bytes()).hexdigest(),
                     reference_height_mm=source["body"]["height_mm"])
        return surf,pivot,extra,stats,views(h)


def run(out,keys,age_root,exe=AGE,baseline=None,fast=False):
    out.mkdir(parents=True,exist_ok=False)
    def check(name,recipe):
        atom(exe,out,name,recipe)
        call(exe,out,"validate",name+".age3d.at")
        args=["check",name+".age3d.at",name]
        if not fast:
            args.extend(["--ssaa",2])
        if baseline:
            args.extend(["--baseline",baseline/name])
        result=call(exe,out,*args)
        if not result["passed"]:
            raise ValueError("AGE check failed for "+name)
        print(name,result["adapter"],result["backend"],len(result["shots"]),"frames",flush=True)

    studio=stage()
    studio["materials"]["wall"]["emission"]=[.034,.040,.052]
    atom(exe,out,"stage",studio)
    (out/"CREDITS.md").write_text(CREDITS,encoding="utf8")
    shutil.copyfile(SETTINGS,out/SETTINGS.name)
    report=dict(version=1,tool_sha256=sha256(exe.read_bytes()).hexdigest(),
                settings_sha256=sha256(SETTINGS.read_bytes()).hexdigest(),
                ssaa=1 if fast else 2,review="pending",people={})
    for key in keys:
        surf,pivot,extra,stats,frames=sample(key,age_root)
        path=out/(key+".glb")
        emit(path,key,surf,pivot,CREDIT,extra)
        stats.update(sha256=sha256(path.read_bytes()).hexdigest(),glb_bytes=path.stat().st_size)
        if fast:
            frames=[s for s in frames if s["name"] in ("front","side","back","face","oblique","profile","openprofile","talk")]
        check(key,world(([actor(key)],frames)))
        report["people"][key]=stats
        write_json(out/(key+"-metrics.json"),stats)
    for tag,group in (("adults",ADULTS),("ages",AGES)):
        if set(group)<=set(keys):
            cast=[actor(key,(i-1.5)*1.09) for i,key in enumerate(group)]
            shots=[shot("lineup",0,0,np.array([0,.864,.035]),8.,15.85)]
            check(tag,world((cast,shots),True))
    write_json(out/"metadata.json",report)


if __name__=="__main__":
    cli=argparse.ArgumentParser(description=__doc__)
    cli.add_argument("output",type=Path)
    cli.add_argument("--people",nargs="+",choices=ALL,default=ALL)
    cli.add_argument("--age-root",type=Path,default=WORK/"ages-v1")
    cli.add_argument("--exe",type=Path,default=AGE)
    cli.add_argument("--baseline",type=Path)
    cli.add_argument("--fast",action="store_true",help="Reduced shots for shape development")
    args=cli.parse_args()
    run(args.output.resolve(),args.people,args.age_root.resolve(),args.exe.resolve(),
        args.baseline.resolve() if args.baseline else None,args.fast)

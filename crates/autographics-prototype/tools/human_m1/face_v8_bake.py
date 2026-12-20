"""Build V8 from immutable V7 GLBs and small registered Atom controls."""
from argparse import ArgumentParser
from hashlib import sha256
from pathlib import Path

from bake import AGE,write_json
from face_v6_views import KEYS,pair,performance
from face_v8_base import Head
from face_v8_model import bake,preset,PRIOR
from face_v8_whole import capture as portrait
from mv_measure import read_json,digest
from nose_fine import SPEC
from nose_studies import capture
from nose_views import render
from verify import require


def recipe(root,k,exe):
    actor,source=pair(root,k)
    _,folder=pair(root,k,True)
    glb=source/(k+".glb")
    control=root/("controls" if actor==k else "studies")/(k+".at")
    ref=root/("refs" if actor==k else "studies")/(k+".png")
    params=preset(actor)
    frozen=read_json(root/"baseline.json")[k]
    require(digest(glb)==frozen["model"] and digest(ref)==frozen["reference"],"V7 baseline changed")
    blob,stats=bake(Head(glb,actor),params)
    record=dict(version=8,actor=actor,label=k.upper() if actor==k else read_json(SPEC)[k]["label"],
                source_sha256=digest(glb),scene_sha256=digest(source/(k+".age3d.at")),
                renderer_sha256=digest(exe),reference_sha256=digest(ref),prior_sha256=digest(PRIOR),
                parameters=params,glb_sha256=sha256(blob).hexdigest(),stats=stats)
    return control,actor,folder,record,blob


def run(root,k,exe,write):
    ctrl,actor,out,record,blob=recipe(root,k,exe)
    if write and not ctrl.exists():
        ctrl.parent.mkdir(exist_ok=True)
        write_json(ctrl,record)
    require(read_json(ctrl)==record,"Changed V8 parameters or geometry")
    glb=out/(k+".glb")
    if write:
        if k==actor:
            out.mkdir(exist_ok=True)
            if not glb.exists():
                with glb.open("xb") as f:
                    f.write(blob)
            require(glb.read_bytes()==blob,"Input drift")
            if not (out/k/"report.json").exists():
                render(root,k,"after",exe)
            performance(root,k,True,exe)
        elif not glb.exists():
            capture(root,out,k,actor,blob,exe)
    require(digest(glb)==record["glb_sha256"] and digest(out/(k+".age3d.at"))==record["scene_sha256"],
            "Changed baked GLB or camera")
    portrait(root,k,"after",exe,write)
    print(k,record["stats"]["vertices"],record["stats"]["triangles"],len(blob),flush=True)


if __name__=="__main__":
    cli=ArgumentParser(description=__doc__)
    cli.add_argument("root",type=Path)
    cli.add_argument("--exe",type=Path,default=AGE)
    cli.add_argument("--keys",nargs="+",choices=KEYS,default=KEYS)
    cli.add_argument("--write",action="store_true")
    args=cli.parse_args()
    for k in args.keys:
        run(args.root.resolve(),k,args.exe.resolve(),args.write)

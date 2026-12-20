"""Freeze the V4 AGE shots, input checksums, and split for V5."""
from argparse import ArgumentParser
from pathlib import Path
import shutil

from bake import AGE, write_json
from mv_measure import read_json, digest
from nose_fine import SPEC
from nose_studies import capture
from nose_views import CENTRES,render,VIEWS
from verify import require

KEYS=(*CENTRES,"a","b","c")


def setup(root,key):
    actor=key if key in CENTRES else read_json(SPEC)[key]["actor"]
    old=root.parent/"nose-v4-final"
    base=old/("after" if key in CENTRES else "studies/param")
    ref=("refs/" if key in CENTRES else "studies/")+key+".png"
    model=key+".glb"
    source=base/model
    report=read_json(old/"report.json")["files_sha256"]
    for src,dst in ((old/ref,root/ref),(source,root/"inputs"/key/"before"/(actor+".glb")),
                    (old/"stage.age3d.at",root/"stage.age3d.at")):
        expected=report[src.relative_to(old).as_posix()]
        if not dst.exists():
            dst.parent.mkdir(exist_ok=True,parents=True)
            shutil.copyfile(src,dst)
        require(digest(src)==expected==digest(dst),"Changed V4 inputs "+str(dst))
    return actor,source


def prepare(root,exe):
    record={}
    old=root.parent/"nose-v4-final"
    for key in KEYS:
        actor,src=setup(root,key)
        before=root/("before" if key in CENTRES else "studies/detail")
        if not (before/key/"report.json").exists():
            if key in CENTRES:
                render(root,key,"before",exe,previous=old)
            else:
                capture(root,before,key,actor,src.read_bytes(),exe)
        names=VIEWS if key in CENTRES else VIEWS[:6]
        hashes={v:digest(before/key/(v+".png")) for v in names}
        require(all(digest(src.parent/key/(v+".png"))==hashes[v] for v in names),"V4 pixel drift")
        require(digest(before/src.name)==digest(src),"V4 model drift")
        record[key]=dict(model=digest(src),frames=hashes)
        print(key,len(names),"V4 baseline frames identical",flush=True)
    out=root/"baseline.json"
    if out.exists():
        require(read_json(out)==record,"Baseline changed")
    else:
        write_json(out,record)


if __name__=="__main__":
    cli=ArgumentParser(description=__doc__)
    cli.add_argument("root",type=Path)
    cli.add_argument("--exe",type=Path,default=AGE)
    args=cli.parse_args()
    prepare(args.root.resolve(),args.exe.resolve())

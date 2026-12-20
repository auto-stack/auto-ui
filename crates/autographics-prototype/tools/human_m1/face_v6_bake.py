"""Bake V6 from a registered V5 GLB and one Atom recipe. No scan files needed."""
from argparse import ArgumentParser
from hashlib import sha256
from pathlib import Path
from tempfile import TemporaryDirectory

from face_v6_finish import Finished
from face_v6_model import check
from face_v6_shape import geometry
from face_v6_views import pair,KEYS
from mv_measure import read_json,digest
from verify import require


def source_for(root,key):
    actor,folder=pair(root,key)
    cfg=root/("controls" if actor==key else "studies")/(key+".at")
    return folder/(key+".glb"),cfg


def bake(source,recipe,output=None,changes=None):
    rec=read_json(recipe)
    require(rec["version"]==6 and digest(source)==rec["source_sha256"],"Expected registered V5 input")
    require(rec["actor"] in ("f1","m1"),"Unknown actor")
    controls=rec["parameters"].copy()
    if changes is not None:
        require(isinstance(changes,dict),"Expected a parameter object")
        controls.update(changes)
    check(controls)
    face=Finished(source,rec["actor"],rec["driver"])
    blob=face.glb(controls)
    stamp=sha256(blob).hexdigest()
    if changes is None:
        require(stamp==rec["glb_sha256"] and face.repair==rec["repair"],"Recipe drift")
    else:
        require(output is not None,"A variant needs an output path")
    if output is not None:
        output.parent.mkdir(exist_ok=True,parents=True)
        with TemporaryDirectory(dir=output.parent) as scratch:
            file=Path(scratch)/source.name
            file.write_bytes(blob)
            result=geometry(face,file)
            require(all(v["crossings"]==0 and v["normal_turn_gt90"]==0 for v in result["samples"].values()),
                    "Variant failed local skin contact or orientation test")
        with output.open("xb") as f:
            f.write(blob)
    return stamp


if __name__=="__main__":
    cli=ArgumentParser(description=__doc__)
    cli.add_argument("root",type=Path,help="V6 review folder or extracted review package")
    cli.add_argument("--keys",nargs="+",choices=KEYS,default=KEYS)
    cli.add_argument("--out",type=Path,help="New GLB output directory. Omit for read-only comparison.")
    cli.add_argument("--override",type=Path,help="Partial object of editable parameters, strict JSON subset of Atom")
    args=cli.parse_args()
    changes=read_json(args.override) if args.override else None
    if args.override and (not isinstance(changes,dict) or not args.out):
        cli.error("Override requires a parameter object and --out")
    for key in args.keys:
        out=args.out/(key+".glb") if args.out else None
        print(key,bake(*source_for(args.root,key),out,changes),flush=True)

"""Rebuild V7 and optionally cache only per-character offsets for local iteration."""
from argparse import ArgumentParser
from pathlib import Path
from hashlib import sha256
import json
from tempfile import TemporaryDirectory

import numpy as np

from face_v6_views import KEYS,pair
from face_v7_model import Head
from face_v7_oral import contact_report
from face_v7_shape import POSES,decoded,check_patch
from mv_measure import digest,read_json
from verify import require


def unpack(rows,values,count):
    require(rows.ndim==1 and rows.dtype.kind in "iu" and 0<len(rows)<=count and
            rows[0]>=0 and rows[-1]<count and np.all(rows[1:]>rows[:-1]),"Invalid sparse addresses")
    require(values.shape==(len(rows),9) and values.dtype==np.float64 and
            np.isfinite(values).all() and np.max(abs(values))<2.0,"Invalid offset table")
    data=np.zeros((count,9))
    data[rows]=values
    return np.split(data,3,axis=1)


def head_from_cache(path,source,actor,recipe):
    with np.load(path,allow_pickle=False) as record:
        require(record["sha"].item()==digest(source) and record["key"].item()==actor,"Wrong recipient")
        count=int(record["count"])
        require(10000<count<200000,"Unsupported row count")
        fields=unpack(record["rows"],record["values"],count)
        gain=json.loads(record["gain"].item())
    return Head(source,actor,None,(gain,*fields,recipe["provenance"]["transfer"]))


def store(cache,h,source):
    v=np.column_stack((h.base,h.smile,h.relief))
    ids=np.flatnonzero((v!=0.).any(1))
    cache.parent.mkdir(exist_ok=True,parents=True)
    with cache.open("xb") as file:
        np.savez_compressed(file,rows=ids.astype("<u4"),values=v[ids],gain=json.dumps(h.m.gain),
                            count=len(v),sha=digest(source),key=h.actor)


def bake(root,k,cache=None,output=None,override=None):
    actor,folder=pair(root,k)
    source=folder/(k+".glb")
    recipe=read_json(root/("controls" if actor==k else "studies")/(k+".at"))
    require(recipe["version"]==7 and recipe["source_sha256"]==digest(source)
            and recipe["actor"]==actor,"Changed V6 registration")
    file=cache/(k+".npz") if cache else None
    if file and file.exists():
        h=head_from_cache(file,source,actor,recipe)
    else:
        h=Head(source,actor,root.parent/"face-v6-lab")
    base=recipe["parameters"]
    blob,_=h.bake(base)
    require(sha256(blob).hexdigest()==recipe["glb_sha256"],"Cached layers or recipe drift")
    if file and not file.exists():
        store(file,h,source)
        clean=head_from_cache(file,source,actor,recipe)
        require(clean.bake(base)[0]==blob,"Lossy cache")
    if override is not None:
        require(output and isinstance(override,dict),"Provide an output directory and a parameter object")
        blob,_=h.bake({**base,**override})
    if output:
        output.mkdir(exist_ok=True,parents=True)
        with TemporaryDirectory(dir=output) as tmp:
            path=Path(tmp)/(k+".glb")
            path.write_bytes(blob)
            pose=decoded(path,h.m)
            require(all(v["total"]==0 for v in contact_report(h.m,h.T,*pose,POSES)),"Oral contact")
            check_patch(h.m,*pose)
        with (output/(k+".glb")).open("xb") as f:
            f.write(blob)
    return sha256(blob).hexdigest()


if __name__=="__main__":
    cli=ArgumentParser(description=__doc__)
    cli.add_argument("root",type=Path)
    cli.add_argument("--keys",nargs="+",choices=KEYS,default=KEYS)
    cli.add_argument("--cache",type=Path,help="Private local character offset cache")
    cli.add_argument("--out",type=Path)
    cli.add_argument("--override",type=Path,help="Partial parameter object in the strict JSON subset of Atom")
    args=cli.parse_args()
    changes=read_json(args.override) if args.override else None
    if args.override and (not isinstance(changes,dict) or not args.out):
        cli.error("Override requires an object and --out")
    for k in args.keys:
        print(k,bake(args.root.resolve(),k,args.cache,args.out,changes),flush=True)

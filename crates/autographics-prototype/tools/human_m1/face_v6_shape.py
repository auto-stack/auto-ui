"""Check the five paired V6 skin surfaces and collect public, numeric evidence."""
from argparse import ArgumentParser
from pathlib import Path

import numpy as np

from bake import write_json
from face_v6_model import check,population_controls
from face_v6_finish import Finished
from face_v6_views import pair,KEYS
from mv_measure import digest,read_json
from verify import require
from verify_nose import _crosses
from nose_v5_mesh import parse,channel

POSES={"rest":(0.,0.),"half_jaw":(.5,0.),"jaw":(1.,0.),"half_expression":(0.,.5),"expression":(0.,1.)}


def geometry(model,path):
    doc,raw=parse(path.read_bytes())
    prim=doc["meshes"][0]["primitives"][0]
    require(doc["nodes"][0]["name"]==model.actor,"Incorrect study parent")
    def mm(obj):
        return channel(doc,raw,obj["POSITION"]).astype(float)*1000.
    p=mm(prim["attributes"])-model.origin
    jaw,expression,_=[mm(t) for t in prim["targets"]]
    require(np.array_equal(channel(doc,raw,prim["indices"]).reshape(-1,3),model.f),"Changed topology")
    # Connected facial skin, excluding tongue and separate tooth inserts.
    mask=model.head&(model.a<48.)&(model.y<9.)&(model.y>-55.)&(model.z>-23.)
    tri=model.f[mask[model.f].all(1)]
    require(len(tri)>3000,"Missing midface")
    samples={}
    for label,(j,e) in POSES.items():
        q=(p+j*jaw+e*expression)[tri]
        n=np.cross(q[:,1]-q[:,0],q[:,2]-q[:,0])
        area=np.linalg.norm(n,axis=1)*.5
        if label=="rest":
            standard=n
        require(np.isfinite(area).all() and area.min()>1.e-10,"Collapsed triangle")
        hits=_crosses(q)
        samples[label]=dict(crossings=len(hits),normal_turn_gt90=int(((n*standard).sum(1)<0.).sum()),
                            min_area_mm2=float(area.min()))
    signals={}
    for name in ("alar","crease","channel","upper_pad","cheek","corner"):
        w=model.guides[name]*mask
        ids=(w>.70*w.max())&(model.x>=0.)
        require(ids.any(),"Empty "+name)
        signals[name]=dict(rows=int(ids.sum()))
        for label,vec in (("rest_change",p-model.p),("expression",expression),("jaw",jaw)):
            signals[name][label]=np.average(vec[ids],axis=0,weights=w[ids]).tolist()
    return dict(samples=samples,triangles=len(tri),signals_mm=signals)


def case(root,key,driver):
    actor,initial=pair(root,key)
    _,destination=pair(root,key,True)
    control=read_json(root/("controls" if actor==key else "studies")/(key+".at"))
    check(control["parameters"])
    a,b=[folder/(key+".glb") for folder in (initial,destination)]
    require(digest(a)==control["source_sha256"] and digest(b)==control["glb_sha256"] and
            control["driver"]==driver,"Stale controls")
    model=Finished(a,actor,driver)
    require(model.glb(control["parameters"])==b.read_bytes(),"Nonreproducible recipe")
    before,after=[geometry(model,file) for file in (a,b)]
    sig=after["signals_mm"]
    summary=[dict(label="V5 闭口相交",value=before["samples"]["rest"]["crossings"],unit="对"),
             dict(label="V6 闭口相交",value=after["samples"]["rest"]["crossings"],unit="对"),
             dict(label="表情时口角上移",value=sig["corner"]["expression"][1],unit="mm"),
             dict(label="表情时颊部上移",value=sig["cheek"]["expression"][1],unit="mm")]
    for obj in (before,after):
        print(key,obj["triangles"],[(n,s["crossings"],s["normal_turn_gt90"]) for n,s in obj["samples"].items()],flush=True)
    return dict(summary=summary,before=before,after=after,glb_sha256=digest(b))


def run(root,write):
    lab=root.parent/"face-v6-lab"
    population=read_json(lab/"population.json")
    driver=population_controls(population)
    result={key:case(root,key,driver) for key in KEYS}
    for key,data in result.items():
        require(all(r["crossings"]==0 and r["normal_turn_gt90"]==0
                    for r in data["after"]["samples"].values()),key+" skin intersection or foldover")
    public=dict(population=population,statistical=read_json(lab/"statistical.json"),external=read_json(lab/"external.json"))
    require(public["statistical"]["basis_sha256"]==population["sha256"],"Inconsistent training basis")
    for name,record in (("shape.json",result),("validation.json",public)):
        if write:
            write_json(root/name,record)
        else:
            require(record==read_json(root/name),"Changed "+name)


if __name__=="__main__":
    cli=ArgumentParser(description=__doc__)
    cli.add_argument("root",type=Path)
    cli.add_argument("--write",action="store_true")
    args=cli.parse_args()
    run(args.root.resolve(),args.write)

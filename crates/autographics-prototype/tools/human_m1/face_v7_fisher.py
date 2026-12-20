"""Fixed-pose, held-out Fisher check on the five baked V6/V7 head pairs.

This is one different subject, not five new identities. The Fisher geometry
is read only after the checksums of all ten baked meshes have been verified.
The newer mesh never contributes to registration. No shape fitting is done.
"""
from argparse import ArgumentParser
from pathlib import Path

import numpy as np

from bake import write_json
from face_v6_external import POLICY,SPLIT,prepare,sample_surface,measure
from face_v6_model import Midface
from face_v6_scan import FISHER_ID,load_fisher_scans
from face_v6_views import KEYS,pair
from mv_measure import read_json,digest
from nose_v5_holdout import rigid
from nose_v5_mesh import parse,channel
from verify import require


REGIONS=("observed","hidden","fold_band","cheek_band")
POLICY7={k:v for k,v in POLICY.items() if k not in
         ("version","neutral_controls","disclaimer","iterations","registration")}
POLICY7.update(version=7,metric=POLICY["metric"].replace("V5/V6","V6/V7"),
               registration="12-step rigid ICP on V6 observed region only. "
               "Both versions share coordinates, face indices, source weights and pose.",
               disclaimer="One unrelated scan, held out from V7 fitting. "
               "No refit or rescaling. These paired surface distances do not imply identity accuracy.")


def inputs(root):
    source=root.parent/"face-v6-review"
    baseline=read_json(root/"baseline.json")
    records={}
    for key in KEYS:
        actor,before=pair(root,key)
        _,after=pair(root,key,True)
        controls=Path("controls" if actor==key else "studies")/(key+".at")
        v6,v7=[read_json(base/controls) for base in (source,root)]
        lo,hi=[digest(folder/(key+".glb")) for folder in (before,after)]
        require(v6["version"]==6 and v7["version"]==7 and v6["actor"]==v7["actor"]==actor
                and lo==baseline[key]["model"]==v6["glb_sha256"]==v7["source_sha256"]
                and hi==v7["glb_sha256"] and lo!=hi,key+" recipe or V6 source drift")
        records[key]=dict(v6=lo,v7=hi)
    names=("face_v7_fisher.py","face_v6_external.py","face_v6_scan.py","nose_scan.py",
           "face_v6_model.py","nose_v5_holdout.py")
    return dict(assets=records,modules={k:digest(Path(__file__).with_name(k)) for k in names})


def registered(model,successor):
    """Keep the old tip origin fixed, including any true tip change in V7."""
    doc,buf=parse(successor.read_bytes())
    prim=doc["meshes"][0]["primitives"][0]
    pos=channel(doc,buf,prim["attributes"]["POSITION"]).astype(float)*1000.-model.origin
    tri=channel(doc,buf,prim["indices"]).reshape(-1,3)
    require(pos.shape==model.p.shape and np.isfinite(pos).all() and np.array_equal(tri,model.f),
            "Paired head mesh mismatch")
    ids,p,faces,visible=prepare(model)
    return p,p+(pos-model.p)[ids],faces,visible


def compare(pair_data,train,test):
    p,new,faces,visible=pair_data
    xyz,normal,area=train
    rot,t=rigid(xyz,normal,area,p,visible)
    # The retained points are first consulted after registration is final.
    q,_,weight=test
    hidden=rot.apply(q)+t
    near=abs(q[:,0])<SPLIT
    require(near.any() and (~near).any(),"Incomplete bilateral holdout")
    parts=dict(observed=(rot.apply(xyz)+t,area),hidden=(hidden,weight),
               fold_band=(hidden[near],weight[near]),cheek_band=(hidden[~near],weight[~near]))
    stages={name:{k:measure(base,faces,points,w) for k,(points,w) in parts.items()}
            for name,base in (("v6",p),("v7",new))}
    stages["delta_mm"]={k:stages["v7"][k]["area_rms_mm"]-stages["v6"][k]["area_rms_mm"]
                        for k in REGIONS}
    return stages


def aggregate(cases):
    summary={}
    for name in REGIONS:
        means={k:float(np.mean([v[k][name]["area_rms_mm"] for v in cases.values()])) for k in ("v6","v7")}
        delta=[v["delta_mm"][name] for v in cases.values()]
        summary[name]=dict(pairs=len(cases),mean_area_rms_mm=means,improved=sum(x<0 for x in delta),
                           worse=sum(x>0 for x in delta),delta_mm=means["v7"]-means["v6"])
    return summary


def run(root):
    locked=inputs(root)
    only=load_fisher_scans(root.parent/"face-v6-scans")
    require(list(only)==[FISHER_ID],"Expected one Fisher scan")
    points,f,meta=only[FISHER_ID]
    train,test,sampling=sample_surface(points,f)
    cases={}
    for key in KEYS:
        actor,before=pair(root,key)
        _,after=pair(root,key,True)
        recipe=read_json(root.parent/"face-v6-review"/("controls" if actor==key else "studies")/(key+".at"))
        model=Midface(before/(key+".glb"),actor,recipe["driver"])
        cases[key]=compare(registered(model,after/(key+".glb")),train,test)
    require(inputs(root)==locked,"Meshes changed during evaluation")
    return dict(protocol=POLICY7,inputs=locked,sampling=sampling,
                source={k:meta[k] for k in ("source","credit","license","units","sha256","source_faces","nose_density")},
                cases=cases,summary=aggregate(cases))


if __name__=="__main__":
    cli=ArgumentParser(description=__doc__)
    cli.add_argument("root",type=Path)
    cli.add_argument("--write",action="store_true")
    args=cli.parse_args()
    root=args.root.resolve()
    out=root.parent/"face-v7-lab"/"fisher.json"
    result=run(root)
    if args.write:
        out.parent.mkdir(parents=True,exist_ok=True)
        write_json(out,result)
    else:
        require(read_json(out)==result,"Fisher evidence changed")
    for k,v in result["cases"].items():
        print(k,[[round(v[s][r]["area_rms_mm"],4) for s in ("v6","v7")] for r in REGIONS])
    print(out)

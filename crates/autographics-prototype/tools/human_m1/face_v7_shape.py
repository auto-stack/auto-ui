"""Read back final GLB, including inserts and both lip banks. All units are mm."""
from argparse import ArgumentParser
from pathlib import Path
from statistics import fmean

import numpy as np

from bake import write_json
from face_v6_finish import area_vector
from face_v6_views import KEYS,pair
from face_v7_model import Head
from face_v7_oral import contact_report
from face_v7_fit import compare_regions,PRIOR
from mv_measure import digest,read_json
from nose_v5_mesh import parse,channel
from verify import require
from verify_nose import _crosses

POSES=[(0.,0.),(.25,0.),(.5,0.),(.75,0.),(1.,0.),(0.,.25),(0.,.5),(0.,.75),(0.,1.),(.5,.5),(1.,1.)]
SKIN_POSES=[POSES[i] for i in (0,2,4,6,8,9,10)]


def decoded(file,m):
    doc,buf=parse(file.read_bytes())
    prim=doc["meshes"][0]["primitives"][0]
    def mm(target):
        return channel(doc,buf,target["POSITION"]).astype(float)*1.e3
    p=mm(prim["attributes"])-m.origin
    jaw,smile,gaze=[mm(t) for t in prim["targets"]]
    require(np.array_equal(m.moves[2],gaze),"Gaze changed")
    return p,jaw,smile


def check_patch(m,p,j,s):
    mask=m.head&(m.a<58.)&(m.y>-60.)&(m.y<51.)&(m.z>-34.)
    face=m.f[mask[m.f].all(1)]
    rest=area_vector(p,face)
    original=area_vector(m.p,face)
    require(np.all((original*rest).sum(1)>0.),"Neutral face reversal")
    result=[]
    for a,b in SKIN_POSES:
        q=p+a*j+b*s
        n=area_vector(q,face)
        areas=.5*np.linalg.norm(n,axis=1)
        hits=_crosses(q[face])
        entry=dict(jaw=a,expression=b,minimum_area=float(areas.min()),tests=len(face),
                   reversals=int(((n*rest).sum(1)<0.).sum()),crossings=len(hits))
        require(entry["minimum_area"]>1.e-10 and not (entry["reversals"] or entry["crossings"]),
                "Degenerate posed face "+str(entry))
        result.append(entry)
    return result


def row(label,value,unit="mm"):
    return dict(label=label,value=value,unit=unit)


def inspect(root,k):
    actor,start=pair(root,k)
    _,end=pair(root,k,True)
    before,after=[folder/(k+".glb") for folder in (start,end)]
    cfg=read_json(root/("controls" if actor==k else "studies")/(k+".at"))
    require(digest(before)==cfg["source_sha256"] and digest(after)==cfg["glb_sha256"],"GLB drift")
    head=Head(before,actor,root.parent/"face-v6-lab")
    m=head.m
    blob,proof=head.bake(cfg["parameters"])
    require(after.read_bytes()==blob,"Rebake mismatch")
    a=contact_report(m,head.T,m.p,*m.moves[:2],POSES)
    p,j,s=decoded(after,m)
    b=contact_report(m,head.T,p,j,s,POSES)
    print(k,"oral",max(q["total"] for q in a),max(q["total"] for q in b),flush=True)
    require(not any(t["total"] for t in b),"Intraoral intersection on export")
    surface=check_patch(m,p,j,s)
    eyes=proof["eye"]
    def aperture(name):
        return fmean(v[name+"_mm"] for v in eyes.values())
    for label in ("neutral","expression"):
        require(aperture(label+"_v7")>3.,"Excessive eyelid closure")
    require(aperture("expression_v7")<aperture("neutral_v7")-.5,"Missing eyelid response")
    reg=cfg["regression"]
    baseline=read_json(root.parent/"face-v6-review"/"report.json")
    nasal=baseline["people" if k==actor else "studies"][k]["errors"]["after"]
    require(set(nasal)==set(reg["nasal"]),"Lost measured angle")
    drift=[reg["nasal"][v]["curve"]-old["curve"] for v,old in nasal.items()]
    guard=compare_regions(reg["before"],reg["after"],drift,read_json(PRIOR)["gates"])
    require(not guard["excess"] and guard["change"]==reg["change"],"Rechecked score failed")
    # Measure actual weighted contributions on V7 rows, not the unconstrained source field.
    c=cfg["parameters"]
    measured=head.relief*c["measured"]
    predicted=head.base*c["dense"]
    motion=head.smile*c["dense"]
    active=np.linalg.norm(predicted,axis=1)+np.linalg.norm(measured,axis=1)>1.e-6
    require(np.count_nonzero(active)>200 and np.max(abs(motion))>.02,"Missing dense transfer")
    def peak(v):
        return float(np.linalg.norm(v,axis=1).max())
    def angular(person):
        return max(entry["total"] for entry in person)
    summary=[row("V6 口内相交峰值",angular(a),"对"),row("V7 口内相交峰值",angular(b),"对"),
             row("中性眼裂",aperture("neutral_v7")),row("表情眼裂",aperture("expression_v7"))]
    return dict(glb_sha256=cfg["glb_sha256"],summary=summary,skin=surface,contacts=dict(v6=a,v7=b),
                rows=int(active.sum()),peaks_mm=dict(predicted=peak(predicted),measured=peak(measured),motion=peak(motion)),
                eyes={n:aperture(n) for n in ("neutral_v6","neutral_v7","expression_v6","expression_v7")})


def run(root,lab,write):
    records={}
    for k in KEYS:
        dest=lab/"shape"/(k+".json")
        if write and dest.exists():
            data=read_json(dest)
            require(data["glb_sha256"]==digest(pair(root,k,True)[1]/(k+".glb")),"Stale checkpoint")
        else:
            data=inspect(root,k)
            if write:
                dest.parent.mkdir(exist_ok=True)
                write_json(dest,data)
        records[k]=data
    if write:
        write_json(root/"shape.json",records)
    else:
        require(read_json(root/"shape.json")==records,"Geometry evidence drift")


if __name__=="__main__":
    cli=ArgumentParser(description=__doc__)
    cli.add_argument("root",type=Path)
    cli.add_argument("--write",action="store_true")
    args=cli.parse_args()
    run(args.root.resolve(),args.root.resolve().parent/"face-v7-lab",args.write)

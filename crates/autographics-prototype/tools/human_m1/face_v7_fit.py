"""AGE-constrained fitting. The original V6 capture defines every guard band."""
from argparse import ArgumentParser
from hashlib import sha256
from pathlib import Path
import shutil
from statistics import fmean

import numpy as np

from bake import AGE,atom,call,write_json
from face_v6_image import observe,compare,box
from face_v6_views import pair,KEYS,performance
from face_v7_model import Head,PRIOR,defaults
from face_v7_oral import contact_report
from mv_measure import read_json,rgb,digest
from nose_contours import compare as curve,describe
from nose_measure import measure
from nose_fine import SPEC
from nose_fit import CALIBRATE,FEATURES
from nose_studies import capture
from nose_views import render,world
from verify import require


def scores(errors,nasal):
    rates=[v["curve"] for v in nasal.values()]
    return dict(nose_mean=fmean(rates),ratio_mean=fmean(v["ratio"] for v in nasal.values()),
                **{k:errors[k] for k in ("philtrum","upper_lip","midface")},
                **({"lip_line":errors["lip_line"]} if "lip_line" in errors else {}))


def compare_regions(base,current,nose_change,gates):
    require(set(base)==set(current) and len(nose_change)>=3,"Unpaired measurements")
    require(all(np.isfinite(q) and q>=0 for d in (base,current) for q in d.values())
            and np.isfinite(nose_change).all(),"Nonfinite measurement")
    drift={k:current[k]-base[k] for k in base}
    drift["nose_single"]=max(nose_change)
    excess={k:x for k,x in drift.items() if x>gates["profile" if k=="midface" else k]}
    # A favourable mean cannot buy back an individual regression.
    loss=(current["midface"]+.20*current["upper_lip"]+.13*current["philtrum"]+
          .12*current.get("lip_line",0.)+1.6*current["nose_mean"]+.48*current["ratio_mean"]+
          2.5*sum(max(0.,v) for v in nose_change))
    return dict(before=base,after=current,change=drift,excess=excess,loss=loss)


def trial_controls(k):
    ref=defaults(k)
    yield ref
    for amount in (.42,1.25):
        yield dict(ref,lip=amount*ref["lip"],channel=amount*ref["channel"],drop=.75*ref["drop"])
    yield dict(ref,drop=.18,lip=0.,channel=0.,dense=.36,measured=.32)
    yield dict(ref,drop=.46,lip=.27,channel=.16,dense=.52,measured=.42)
    yield dict(ref,drop=.95,lip=-.38,channel=-.16,dense=.8,measured=.52)
    yield dict(ref,drop=1.10,lip=-.92,channel=-.32,dense=.52,measured=.38)


def refinements(k):
    """Secondary search near V6 aperture and lip contact boundaries."""
    ref=defaults(k)
    if k=="a":
        yield "r",[dict(ref,skin=w,dense=d,measured=r) for w,d,r in
                   ((.42,.4,.29),(.61,.58,.44),(.97,.83,.54),(.42,.18,.14),(.95,.24,.26))]
    elif k=="m1":
        yield "r",[dict(ref,drop=d,lip=l,channel=h) for d,l,h in
                   ((-.09,-.12,.04),(-.19,-.31,.10),(-.23,-.12,-.06),(-.04,.02,.04),(-.12,-.45,-.05),(-.25,-.24,.04))]
        yield "s",[dict(ref,drop=d,lip=l,channel=h,lash=w,bow=b) for d,l,h,w,b in
                   ((.08,-.25,.04,.24,.22),(.00,-.24,.17,.32,.35),(.05,-.16,.02,.42,.25),(.12,-.32,.10,.08,.12),
                    (.0,-.11,.10,.15,.56),(.03,-.25,.085,.06,.28),(.04,-.32,.11,.04,.2),(-.04,-.29,.1,.4,.32))]
        yield "t",[dict(ref,drop=d,lip=l,channel=h,lash=.42,bow=.2,dense=w) for d,l,h,w in
                   ((.09,-.25,-.15,.66),(.09,-.26,-.36,.66),(.12,-.31,-.25,.56),(.12,-.33,-.15,.33),
                    (.12,-.18,-.045,.28),(.12,-.2,-.1,.45),(.12,-.24,-.22,.78),(.12,-.22,-.18,.65))]
    else:
        targets={"f1":[(1.15,-.31,-1.45),(1.1,-.24,-1.7),(1.32,-.38,-1.28),(.94,-.15,-1.55)],
                 "c":[(1.3,-.57,.10),(1.35,-.75,.15),(1.6,-.39,.12),(1.72,-.68,.05)],
                 "b":[(.75,.5,.42),(.72,.66,.39),(.4,.46,.65)]}
        yield "s",[dict(ref,drop=d,lip=l,channel=h) for d,l,h in targets[k]]


class Study:
    def __init__(self,root,k,exe):
        self.root,self.key,self.exe=root,k,exe
        self.actor,self.source=pair(root,k)
        self.person=self.actor==k
        self.old=root.parent/"face-v6-review"
        self.lab=root.parent/"face-v7-lab"
        self.path=self.source/(k+".glb")
        self.control=root/("controls" if self.person else "studies")/(k+".at")
        self.plate=root/("refs" if self.person else "studies")/(k+".png")
        self.head=Head(self.path,self.actor,root.parent/"face-v6-lab")
        self.work=self.lab/"fit"/k
        data=read_json(self.old/"report.json")["people" if self.person else "studies"][k]
        require(digest(self.path)==data["glb_sha256"] and digest(self.plate)==data["reference_sha256"]
                and digest(self.source/(k+".age3d.at"))==data["scene_sha256"],"Changed V6 source")
        self.used=data["measured_views"]
        self.before=data["errors"]["after"]
        self.views=read_json(self.old/"midface.json")["cases"][k]
        self.gates=read_json(PRIOR)["gates"]
        self.ref={}
        self.shape={}
        image=rgb(self.plate)
        for v in self.used:
            l,t,r,b=box(v)
            self.ref[v]=describe(image[t:b,l:r],v)
            self.shape[v]=measure(image[t:b,l:r],v)
        self.identity=dict(version=7,actor=self.actor,label=k.upper() if self.person else read_json(SPEC)[k]["label"],
            reference_sha256=digest(self.plate),source_sha256=digest(self.path),renderer_sha256=digest(exe),
            scene_sha256=data["scene_sha256"],prior_sha256=digest(PRIOR))

    def metric(self,folder):
        images={v:rgb(folder/(v+".png")) for v in self.used}
        old,new={},{}
        for v in ("profile","front"):
            prior=self.views[v]
            if not prior["ok"]:
                continue
            item=compare(v,dict(reference=prior["reference"],before=prior["after"],after=observe(images[v],v)))
            require(item["ok"],"Lost midface angle "+v)
            old.update({k:d["before"] for k,d in item["errors"].items()})
            new.update({k:d["after"] for k,d in item["errors"].items()})
        nasal={}
        for v in self.used:
            q=curve(self.ref[v],describe(images[v],v))
            obs=measure(images[v],v)
            require(obs["ok"] and q["ok"],"Lost nasal view "+v)
            ratio=fmean(100*abs(self.shape[v]["features"][n]-obs["features"][n]) for n in FEATURES[v])
            nasal[v]=dict(curve=q["error"]*100.,ratio=ratio)
        drift=[nasal[v]["curve"]-self.before[v]["curve"] for v in self.used]
        return dict(**compare_regions(scores(old,self.before),scores(new,nasal),drift,self.gates),nasal=nasal)

    def trial(self,c,tag):
        out=self.work/tag
        actor=self.actor
        m=self.head.m
        p,j,s=self.head.pose(c)
        test=contact_report(m,self.head.T,p,j,s,[(0.,0.)])
        require(test[0]["total"]==0,"Closed mouth contact")
        blob,_=self.head.bake(c)
        out.mkdir(parents=True,exist_ok=False)
        (out/(actor+".glb")).write_bytes(blob)
        shutil.copyfile(self.source/"stage.age3d.at",out/"stage.age3d.at")
        scene=world(self.root.parent/"multiview",actor)
        scene["shots"]=[s for s in scene["shots"] if s["name"] in CALIBRATE]
        atom(self.exe,out,actor,scene)
        for retry in range(2):
            try:
                report=call(self.exe,out,"check",actor+".age3d.at",out/actor,"--ssaa",2)
                break
            except RuntimeError:
                if retry or not (out/actor/"report.json").exists() or read_json(out/actor/"report.json").get("status")!="pending":
                    raise
                (out/actor).rename(out/"interrupted")
        require(report["passed"],"AGE capture failed")
        return dict(**self.metric(out/actor),sha256=sha256(blob).hexdigest())

    def search(self,variants,group):
        history=[]
        for i,c in enumerate(variants):
            tag=group+str(i)
            item=dict(tag=tag,parameters=c)
            history.append(item)
            try:
                item.update(self.trial(c,tag))
                print(self.key,tag,round(item["loss"],3),[round(x,3) for x in item["after"].values()],
                      list(item["excess"]),flush=True)
            except ValueError as exc:
                item.update(rejected=str(exc))
                print(self.key,tag,str(exc),flush=True)
        self.work.mkdir(parents=True,exist_ok=True)
        write_json(self.work/(group+".json"),dict(attempts=history,**self.identity))

    def choose(self):
        choices=[]
        for path in sorted(self.work.glob("*.json")):
            log=read_json(path)
            require(all(v==log[k] for k,v in self.identity.items()),"Stale search log")
            for item in log["attempts"]:
                if "loss" in item and not item["excess"]:
                    choices.append(item)
        for best in sorted(choices,key=lambda x:x["loss"]):
            c=best["parameters"]
            p,j,s=self.head.pose(c)
            guard=contact_report(self.head.m,self.head.T,p,j,s,[(.5,0.),(1.,0.),(0.,.5),(0.,1.),(.5,.5),(1.,1.)])
            if any(x["total"] for x in guard):
                continue
            blob,detail=self.head.bake(c)
            require(sha256(blob).hexdigest()==best["sha256"],"Baked candidate changed")
            rec=dict(**self.identity,parameters=c,glb_sha256=best["sha256"],trial=best["tag"],
                     regression=best,provenance=detail)
            self.control.parent.mkdir(exist_ok=True)
            write_json(self.control,rec)
            print(self.key,"selected",best["tag"],flush=True)
            return
        raise ValueError("No candidate meets V7 contract for "+self.key)

    def replay(self):
        rec=read_json(self.control)
        require(all(v==rec[k] for k,v in self.identity.items()),"V7 recipe input drift")
        blob,_=self.head.bake(rec["parameters"])
        require(sha256(blob).hexdigest()==rec["glb_sha256"],"V7 replay changed")
        k=self.key
        out=pair(self.root,k,True)[1]
        if self.person:
            out.mkdir(exist_ok=True)
            with (out/(k+".glb")).open("xb") as f:
                f.write(blob)
            render(self.root,k,"after",self.exe)
            performance(self.root,k,True,self.exe)
        else:
            capture(self.root,out,k,self.actor,blob,self.exe)
        errors=self.metric(out/k)
        require(not errors["excess"] and errors["after"]==rec["regression"]["after"],"Final render drift")
        print(k,"replayed",flush=True)


if __name__=="__main__":
    cli=ArgumentParser(description=__doc__)
    cli.add_argument("root",type=Path)
    cli.add_argument("--exe",type=Path,default=AGE)
    cli.add_argument("--keys",nargs="+",choices=KEYS,default=KEYS)
    cli.add_argument("--phase",choices=("search","select","replay","all"),default="all")
    args=cli.parse_args()
    for key in args.keys:
        case=Study(args.root.resolve(),key,args.exe.resolve())
        if args.phase in ("search","all"):
            case.search(trial_controls(key),"p")
            for group,values in refinements(key):
                case.search(values,group)
        if args.phase in ("select","all"):
            case.choose()
        if args.phase in ("replay","all"):
            case.replay()

"""Rank procedural facial surfaces on V5's frozen references and AGE cameras."""
from argparse import ArgumentParser
from hashlib import sha256
from pathlib import Path
import shutil
from statistics import fmean

import numpy as np
from scipy.optimize import lsq_linear

from bake import AGE,call,atom,write_json
from face_v6_image import observe,compare,box
from face_v6_model import PRIOR,Midface,BOUNDS,population_controls
from face_v6_views import pair,performance,KEYS
from mv_measure import rgb,digest,read_json
from nose_fine import SPEC
from nose_contours import describe,compare as curve
from nose_fit import CALIBRATE
from nose_views import CENTRES,world,render
from nose_studies import capture
from verify import require
from verify_nose import _glb,_crosses


def oral_check(model,data):
    """Local neutral mouth check on skin triangles only; full checks follow export."""
    from nose_v5_mesh import parse,channel
    doc,raw=parse(data)
    p=channel(doc,raw,0).astype(float)*1000.-model.origin
    mask=model.head&(model.a<28.)&(model.y<-22.)&(model.y>-52.)&(model.z>-19.)
    tri=model.f[mask[model.f].all(1)]
    require(not len(_crosses(p[tri])),"Lip intersection")


class Fit:
    def __init__(self,root,key,exe):
        actor,source=pair(root,key)
        self.initial=source
        self.destination=pair(root,key,True)[1]
        self.key,self.actor=key,actor
        self.root,self.exe=root,exe
        self.person=key in CENTRES
        self.ref=root/("refs" if self.person else "studies")/(key+".png")
        self.control=root/("controls" if self.person else "studies")/(key+".at")
        self.trials=root/"trials"/key
        self.prior=read_json(PRIOR)
        path=source/(key+".glb")
        self.rig=population_controls(read_json(root.parent/"face-v6-lab"/"population.json"))
        self.model=Midface(path,actor,self.rig)
        self.identity=dict(version=6,actor=actor,label=key.upper() if self.person else read_json(SPEC)[key]["label"],
            source_sha256=digest(path),reference_sha256=digest(self.ref),renderer_sha256=digest(exe),
            prior_sha256=digest(PRIOR),driver=self.rig,scene_sha256=digest(source/(key+".age3d.at")))
        self.targets={}
        self.frames={}
        image=rgb(self.ref)
        for v in CALIBRATE:
            x,y,a,b=box(v)
            self.targets[v]=image[y:b,x:a]
            self.frames[v]=rgb(source/key/(v+".png"))
        self.reference={v:observe(self.targets[v],v) for v in ("profile","front")}
        self.base={v:observe(self.frames[v],v) for v in self.reference}
        self.contours={v:describe(self.targets[v],v) for v in CALIBRATE}
        self.ref_error={v:curve(self.contours[v],describe(self.frames[v],v)) for v in CALIBRATE}
        self.available=[v for v,s in self.ref_error.items() if s["ok"]]

    def observation(self,path):
        shots={v:rgb(path/(v+".png")) for v in CALIBRATE}
        changes={}
        signals=[]
        for v in ("profile","front"):
            item=compare(v,dict(reference=self.reference[v],before=self.base[v],after=observe(shots[v],v)))
            if (self.reference[v]["ok"] and self.base[v]["ok"]) or v=="profile":
                require(item["ok"],"Missing midface measurement "+v)
                changes.update(item["errors"])
                dr=100.*(np.array(item["after"]["curve"])-self.reference[v]["curve"])
                if v=="profile":
                    signals.append(dr[32:]/np.sqrt(len(dr)-32))
                    signals.append(.66*dr[:32]/np.sqrt(32))
                else:
                    signals.append(.14*dr/np.sqrt(len(dr)))
        penalties={}
        for v in self.available:
            ref=self.contours[v]
            test=describe(shots[v],v)
            q=curve(ref,test)
            require(q["ok"],"Missing nasal view "+v)
            penalties[v]=100.*(q["error"]-self.ref_error[v]["error"])
            if v!="profile":
                drift=100.*(np.array(test["curve"])-ref["curve"]).ravel()
                signals.append(.46*drift/np.sqrt(len(drift)))
        score=changes["midface"]["after"]+.09*changes.get("lip_line",{}).get("after",0.)
        score+=.65*changes["nose"]["after"]+1.35*fmean(max(0.,v) for v in penalties.values())
        return float(score),np.concatenate(signals),{k:v["after"] for k,v in changes.items()},penalties

    def trial(self,parameters,tag):
        blob=self.model.glb(parameters)
        oral_check(self.model,blob)
        folder=self.trials/tag
        folder.mkdir(parents=True,exist_ok=False)
        (folder/(self.actor+".glb")).write_bytes(blob)
        shutil.copyfile(self.initial/"stage.age3d.at",folder/"stage.age3d.at")
        scene=world(self.root.parent/"multiview",self.actor)
        scene["shots"]=[s for s in scene["shots"] if s["name"] in CALIBRATE]
        atom(self.exe,folder,self.actor,scene)
        try:
            report=call(self.exe,folder,"check",self.actor+".age3d.at",folder/self.actor,"--ssaa",2)
        except RuntimeError:
            pending=folder/self.actor/"report.json"
            if not pending.exists() or read_json(pending).get("status")!="pending":
                raise
            (folder/self.actor).rename(folder/"interrupted")
            report=call(self.exe,folder,"check",self.actor+".age3d.at",folder/self.actor,"--ssaa",2)
        require(report["passed"],"AGE render error")
        return self.observation(folder/self.actor),sha256(blob).hexdigest()

    def solve(self):
        require(not self.control.exists() and not self.trials.exists(),"Preserving existing trials")
        center={**self.prior["controls"][self.key],**self.prior["fit"][self.key]}
        limits=np.array(list(BOUNDS.values()))
        samples=[]
        history=[]
        def evaluate(x):
            tag=f"{len(history):02}"
            x=np.clip(x,*limits.T).round(6)
            parameters=dict(zip(BOUNDS,x.tolist()))
            item=dict(trial=tag,parameters=parameters)
            history.append(item)
            try:
                (value,signal,metrics,drift),sha=self.trial(parameters,tag)
                item.update(score=value,metrics=metrics,nasal_curve_drift=drift,glb_sha256=sha)
                samples.append((item,signal,x))
                print(self.key,tag,"cost",round(value,3),"profile",round(metrics["midface"],2),
                      "seam",round(metrics.get("lip_line",-1.),2),flush=True)
            except ValueError as exc:
                item["rejected"]=str(exc)
                print(self.key,tag,"rejected",exc,flush=True)
        for probe in [{},*self.prior["probes"]]:
            evaluate(np.array([center[k]+probe.get(k,0.) for k in BOUNDS]))
        for amount in (.86,1.,.66,.48):
            require(len(samples)>=2,"Not enough measurable camera probes")
            best=min(samples,key=lambda x:x[0]["score"])
            other=[x for x in samples if x is not best]
            n=len(other)
            A=np.column_stack([s-best[1] for _,s,_ in other])
            weights=lsq_linear(np.vstack([A,.42*np.eye(n)]),np.r_[-best[1],np.zeros(n)],bounds=(-.72,.72))
            require(weights.success,"Refinement failed")
            evaluate(best[2]+amount*sum(w*(q-best[2]) for w,(_,_,q) in zip(weights.x,other)))
        winner=min(samples,key=lambda x:x[0]["score"])[0]
        _glb(self.trials/winner["trial"]/(self.actor+".glb"))
        self.control.parent.mkdir(exist_ok=True)
        write_json(self.trials/"search.json",dict(winner=winner["trial"],attempts=history))
        write_json(self.control,dict(**self.identity,parameters=winner["parameters"],
            trial=winner["trial"],glb_sha256=winner["glb_sha256"]))
        print(self.key,"selected",winner["trial"],flush=True)

    def replay(self):
        control=read_json(self.control)
        require(all(control[k]==v for k,v in self.identity.items()),"Input provenance drift")
        if "finish_sha256" in control:
            from face_v6_finish import Finished
            require(control["finish_sha256"]==digest(Path(__file__).with_name("face_v6_finish.py")),
                    "Changed finishing step")
            if not isinstance(self.model,Finished):
                self.model=Finished(self.initial/(self.key+".glb"),self.actor,self.rig)
        data=self.model.glb(control["parameters"])
        require(sha256(data).hexdigest()==control["glb_sha256"],"Baked model changed")
        if self.person:
            self.destination.mkdir(exist_ok=True)
            with (self.destination/(self.key+".glb")).open("xb") as out:
                out.write(data)
            render(self.root,self.key,"after",self.exe)
            performance(self.root,self.key,True,self.exe)
        else:
            capture(self.root,self.destination,self.key,self.actor,data,self.exe)
        require(digest(self.destination/(self.key+".age3d.at"))==control["scene_sha256"],"Changed V5 scene")


if __name__=="__main__":
    cli=ArgumentParser(description=__doc__)
    cli.add_argument("root",type=Path)
    cli.add_argument("--exe",type=Path,default=AGE)
    cli.add_argument("--keys",nargs="+",choices=KEYS,default=KEYS)
    cli.add_argument("--phase",choices=("solve","replay","both"),default="both")
    args=cli.parse_args()
    for key in args.keys:
        case=Fit(args.root.resolve(),key,args.exe.resolve())
        if args.phase!="replay":
            case.solve()
        if args.phase!="solve":
            case.replay()

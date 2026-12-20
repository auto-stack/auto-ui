"""Fit and replay V5 by querying AGE. The four original camera views stay fixed."""
from argparse import ArgumentParser
from pathlib import Path
from hashlib import sha256
from statistics import fmean
import numpy as np
from scipy.optimize import lsq_linear

from bake import AGE,write_json
from mv_measure import read_json,digest,rgb
from nose_anatomy import LIMITS
from nose_contours import describe
from nose_fine import SPEC,plate,radial_delta
from nose_fit import CALIBRATE
from nose_soft import curvature_delta
from nose_studies import capture
from nose_v4_fit import Case
from nose_v5_base import KEYS,setup
from nose_v5_basis import K,chart_for,load
from nose_v5_mesh import Patch
from nose_views import CENTRES,render
from verify import require
from verify_nose import inspect_mesh

PRIOR=Path(__file__).with_name("nose_v5.at")
N=len(LIMITS)


def solve_signal(chart,high,field):
    """Regularized projection onto the mixed dictionary, no dense displacement stored."""
    A=high.reshape(-1,K)
    w=np.repeat(chart.areas*chart.locked,3)
    return np.linalg.solve(A.T@(w[:,None]*A)+np.eye(K)*.64,A.T@(w*field.ravel()))


def probes(chart,high,target,old):
    arc,_=curvature_delta(chart.p,target["profile"],old["profile"])
    paired={v:(t if old[v]["ok"] else {"ok":False}) for v,t in target.items()}
    aperture,_,_=radial_delta(chart.p,chart.rim,paired,old)
    def proj(delta):
        x=solve_signal(chart,high,delta)
        return x/max(1.,np.max(abs(x))/.82)
    crest=proj(arc)
    radial=proj(aperture)
    # The exterior cannot explain the whole of a dark opening. Probe the
    # rim radial / lift directions and the scanned modes separately.
    skin=radial.copy()
    skin[-24:]=0.
    r=radial-skin
    extent=r.copy()
    extent[1::2]=0.
    lift=r-extent
    return np.array([crest,skin,extent,lift])


def rank(error,base):
    require(set(error)==set(base),"Missing observation")
    result=fmean(v["ratio"]+1.70*v["curve"]+.24*v["turn"] for v in error.values())
    # Penalize average and large single-view regressions independently.
    for k in ("ratio","curve"):
        diff=[row[k]-base[v][k] for v,row in error.items()]
        result+=1.6*max(0.,fmean(diff))+.48*max(0.,max(diff)-.35)
    return result


def vector(d):
    return np.array([d.get(k,0.) for k in LIMITS]+list(d.get("residual",[0.]*K)))


class Fit(Case):
    def __init__(self,root,key,exe):
        self.root,self.key,self.exe=root,key,exe
        self.actor,_=setup(root,key)
        self.person=key in CENTRES
        self.label=key.upper() if self.person else read_json(SPEC)[key]["label"]
        self.original=root/("before" if self.person else "studies/detail")
        self.destination=root/("after" if self.person else "studies/param")
        self.control=root/("controls" if self.person else "studies")/(key+".at")
        self.ref=root/("refs" if self.person else "studies")/(key+".png")
        self.trials=root/"trials"/key
        self.prior=read_json(PRIOR)
        self.goal,self.target=plate(self.ref)
        self.active=[v for v in CALIBRATE if self.target[v]["ok"]]
        self.base=self.measure(self.original,key,strict=False)[0]
        self.active=list(self.base)
        require(len(self.active)>=(4 if self.person else 3),"Insufficient paired observations")
        chart=chart_for(root,key)
        self.chart=Patch(chart,load(root,key,chart))
        self.identity=dict(version=5,actor=self.actor,label=self.label,
                source_sha256=digest(self.original/(key+".glb")),renderer_sha256=digest(exe),
                basis_sha256=digest(root/"basis"/(key+".npz")),reference_sha256=digest(self.ref),
                scene_sha256=digest(self.original/(key+".age3d.at")),prior_sha256=digest(PRIOR))
        require(self.identity["source_sha256"]==sha256(chart.original).hexdigest(),"Changed V4 chart")

    def solve(self):
        require(not self.control.exists() and not self.trials.exists(),"Keep existing trial data")
        old={v:describe(rgb(self.original/self.key/(v+".png")),v) for v in CALIBRATE}
        directions=probes(self.chart.c,self.chart.high,self.target,old)
        centre=vector(self.prior["seed"][self.key])
        limits=np.array([*LIMITS.values(),*([(-2.5,2.5)]*K)])
        log=[]
        samples=[]
        def evaluate(x):
            tag=f"{len(log):02}"
            x=np.clip(x,*limits.T).round(7)
            params=dict(zip(LIMITS,x[:N].tolist()),residual=x[N:].tolist(),lining=self.prior["lining"])
            rec=dict(trial=tag,parameters=params)
            log.append(rec)
            try:
                folder=self.trials/tag
                rec["glb_sha256"]=self.trial(params,folder,None)
                errors,residual=self.measure(folder,self.actor)
                score=rank(errors,self.base)
                rec.update(errors=errors,score=score)
                print(self.key,tag,round(score,4),[round(e["ratio"],3) for e in errors.values()],flush=True)
                samples.append((rec,residual,x))
            except ValueError as e:
                rec["rejected"]=str(e)
                print(self.key,tag,"rejected",e,flush=True)
        # Topology-only control is always rendered. It is not a residual fit.
        evaluate(centre*0.)
        mixed=np.r_[np.zeros(N),directions.sum(0)]
        evaluate(centre+.44*mixed)
        evaluate(.27*mixed)
        for j,d in enumerate(directions):
            evaluate(.32*centre+.19*mixed+np.r_[np.zeros(N),d]*(1.3 if j>=2 else .92))
        for j,delta in enumerate(self.prior["probes"]):
            evaluate(.54*centre+.32*mixed+vector(delta))
        for step in self.prior["steps"]:
            require(len(samples)>1,"No measurable candidates")
            best=min(samples,key=lambda it:it[0]["score"])
            others=[x for x in samples if x is not best]
            A=np.column_stack([x[1]-best[1] for x in others])
            n=len(others)
            w=lsq_linear(np.vstack([A,.42*np.eye(n)]),np.r_[-best[1],np.zeros(n)],bounds=(-.72,.82))
            require(w.success,"Local fit failed")
            evaluate(best[2]+step*sum(s*(x[2]-best[2]) for s,x in zip(w.x,others)))
        for sample,_,_ in sorted(samples,key=lambda it:it[0]["score"]):
            if not any(sample["parameters"]["residual"]):
                continue
            try:
                info=inspect_mesh(self.trials/sample["trial"]/(self.actor+".glb"))
                break
            except ValueError as e:
                sample["rejected"]=str(e)
        else:
            raise ValueError("All V5 solutions invalid")
        write_json(self.trials/"search.json",dict(before=self.base,attempts=log,winner=sample["trial"],
                   geometry=info["local"],v4_score=rank(self.base,self.base)))
        self.control.parent.mkdir(exist_ok=True)
        write_json(self.control,dict(**self.identity,parameters=sample["parameters"],trial=sample["trial"],
                                     glb_sha256=sample["glb_sha256"]))
        print(self.key,"selected",sample["trial"],sample["score"],"V4",rank(self.base,self.base),flush=True)

    def replay(self):
        rec=read_json(self.control)
        require(all(rec[k]==v for k,v in self.identity.items()),"Changed frozen input")
        blob=self.chart.glb(rec["parameters"])
        require(sha256(blob).hexdigest()==rec["glb_sha256"],"V5 output drift")
        if self.person:
            self.destination.mkdir(exist_ok=True)
            with (self.destination/(self.key+".glb")).open("xb") as f:
                f.write(blob)
            render(self.root,self.key,"after",self.exe)
        else:
            capture(self.root,self.destination,self.key,self.actor,blob,self.exe)
        require(digest(self.destination/(self.key+".age3d.at"))==rec["scene_sha256"],"Changed lighting")

if __name__=="__main__":
    cli=ArgumentParser(description=__doc__)
    cli.add_argument("root",type=Path)
    cli.add_argument("--exe",type=Path,default=AGE)
    cli.add_argument("--keys",nargs="+",choices=KEYS,default=KEYS)
    cli.add_argument("--phase",choices=["solve","replay","both"],default="both")
    args=cli.parse_args()
    for key in args.keys:
        case=Fit(args.root.resolve(),key,args.exe.resolve())
        if args.phase!="replay":
            case.solve()
        if args.phase!="solve":
            case.replay()

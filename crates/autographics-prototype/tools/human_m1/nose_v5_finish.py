"""Second pass for the two adults. Keep the original run and the frozen independent split."""
from argparse import ArgumentParser
from pathlib import Path
import shutil

import numpy as np
from scipy.optimize import lsq_linear

from bake import AGE,write_json
from mv_measure import read_json,digest
from nose_anatomy import LIMITS
from nose_v5_basis import K
from nose_v5_fit import Fit,vector,rank,N
from nose_v5_mesh import BOUNDS
from nose_views import CENTRES
from verify import require
from verify_nose import inspect_mesh


def summary_only(prior):
    report=read_json(prior/"holdout.json")
    for group in report["metrics"].values():
        for subject in group.values():
            for fold in subject.values():
                for score in fold.values():
                    score.pop("distance_mm",None)
    return report


def stage(prior,output):
    require(output.parent==prior.parent and not output.exists(),"New sibling directory required")
    output.mkdir()
    for name in ["inputs","basis","refs","studies","before","trials/a","trials/b","trials/c"]:
        shutil.copytree(prior/name,output/name)
    write_json(output/"holdout.json",summary_only(prior))
    for name in ["baseline.json","holdout-protocol.json","stage.age3d.at"]:
        shutil.copyfile(prior/name,output/name)


def refine(prior,case,extra=False):
    key=case.key
    require(not case.trials.exists() and not case.control.exists(),"Existing adult refinement")
    previous=read_json(prior/"controls"/(key+".at"))
    require(all(previous[k]==v for k,v in case.identity.items()),"Different first pass")
    attempts=[]
    samples=[]
    limits=np.array([*LIMITS.values(),*([(-2.5,2.5)]*K),*BOUNDS.values()])
    def trial(x):
        x=np.clip(x,*limits.T).round(7)
        tag=f"{len(attempts):02}"
        rec=dict(trial=tag,parameters=dict(zip(LIMITS,x[:N].tolist()),
                 residual=x[N:N+K].tolist(),lining=dict(zip(BOUNDS,x[N+K:].tolist()))))
        attempts.append(rec)
        try:
            folder=case.trials/tag
            rec["glb_sha256"]=case.trial(rec["parameters"],folder,None)
            err,r=case.measure(folder,case.actor)
            rec.update(score=rank(err,case.base),errors=err)
            samples.append((rec,r,x))
            print(key,tag,round(rec["score"],3),[round(e["ratio"],2) for e in err.values()],flush=True)
        except ValueError as e:
            rec["rejected"]=str(e)
    params=previous["parameters"]
    start=np.r_[vector(params),[params["lining"][k] for k in BOUNDS]]
    trial(start)
    require(attempts[0]["glb_sha256"]==previous["glb_sha256"],"First pass not repeatable")
    # Probe aperture quadrants independently, including the inner corners
    # where moving both wings together also changes apparent separation.
    base=start.copy()
    base[-4:]=[.052,.155,.042,.18]
    trial(base)
    def move(sectors,semantic=None,lining=None):
        z=base.copy()
        for sector,radial,lift in sectors:
            i=N+K-24+sector*2
            z[i:i+2]+=[radial,lift]
        if semantic:
            z[:-4]+=vector(semantic)
        if lining:
            z[-4:]+=lining
        trial(z)
    move([(1,-.37,.15),(2,-.54,.06),(3,-.18,0.)])
    move([(0,.45,.13),(11,.22,.2),(10,.16,.08)])
    move([(4,.28,-.28),(5,.51,-.12),(6,.29,-.16)])
    move([(7,-.41,.16),(8,-.19,.12),(9,.18,-.08)])
    move([(9,.28,.36),(10,.52,.23),(11,.32,0.)])
    move([(0,-.27,-.28),(1,-.38,-.21),(11,.17,-.26)])
    move([(4,-.21,.18),(5,-.19,0.),(6,.21,.13)],dict(spacing=.083))
    move([],dict(pitch=-.14,floor=-.20,rise=.14))
    move([],dict(taper=-.17,aperture=.012,keel=-.06))
    move([],dict(length=.11 if key=="f1" else -.095,ridge=.04))
    move([],dict(lateral=.14,oblique=-.16,flare=-.1),[.03,.08,-.075,0.])
    move([],dict(medial=-.17,dome=.13,hook=.08,crease=.09),[-.02,0.,.06,.073])
    if extra:
        # When a width term deteriorates, sample independent edge sectors
        # rather than coupling both corners through a global aperture scale.
        # No held-out scan contributes to this image-only adjustment.
        side=base.copy()
        side[:-4]+=vector(dict(length=-.046,spacing=.044,oblique=-.061,lateral=.073))
        side[-4:]=[.043,.08,-.029,.20]
        for j,dr,dh in [(9,.3,.18),(10,.42,.25),(8,.47,.18),(7,-.43,.23),(3,.44,-.27),
                        (2,-.31,-.21),(1,-.53,-.28),(6,.23,.28),(5,.29,-.24),
                        (11,.42,-.13),(0,.46,.21),(4,-.38,.22)]:
            z=side.copy()
            i=N+K-24+j*2
            z[i:i+2]+=[dr,dh]
            trial(z)
        trial(side)
    for step in [.81,.60,1.,.43,.70,.62,.48]:
        best=min(samples,key=lambda sample:sample[0]["score"])
        others=[s for s in samples if s is not best]
        A=np.column_stack([s[1]-best[1] for s in others])
        # Approximate the absolute-value cost, with bounded probe contributions.
        w=1./np.sqrt(np.maximum(abs(best[1]),.32))
        n=len(others)
        b=lsq_linear(np.vstack([w[:,None]*A,.38*np.eye(n)]),np.r_[-w*best[1],np.zeros(n)],
                     bounds=(-.72,.72))
        require(b.success,"Refinement failed")
        trial(best[2]+step*sum(x*(sample[2]-best[2]) for x,sample in zip(b.x,others)))
    for winner,_,_ in sorted(samples,key=lambda sample:sample[0]["score"]):
        try:
            info=inspect_mesh(case.trials/winner["trial"]/(key+".glb"))
            break
        except ValueError as exc:
            winner["rejected"]=str(exc)
    else:
        raise ValueError("No valid candidate")
    write_json(case.trials/"search.json",dict(before=case.base,attempts=attempts,winner=winner["trial"],
               geometry=info["local"],v4_score=rank(case.base,case.base),starting_glb=previous["glb_sha256"]))
    case.control.parent.mkdir(exist_ok=True)
    write_json(case.control,dict(**case.identity,parameters=winner["parameters"],trial=winner["trial"],
                                glb_sha256=winner["glb_sha256"]))
    case.replay()


if __name__=="__main__":
    cli=ArgumentParser(description=__doc__)
    cli.add_argument("prior",type=Path)
    cli.add_argument("output",type=Path)
    cli.add_argument("--stage",action="store_true")
    cli.add_argument("--extra",action="store_true",help="Expand the independent sector search")
    cli.add_argument("--keys",nargs="+",choices=list(CENTRES),default=list(CENTRES))
    cli.add_argument("--exe",type=Path,default=AGE)
    args=cli.parse_args()
    prior,out=args.prior.resolve(),args.output.resolve()
    if args.stage:
        stage(prior,out)
    else:
        for key in args.keys:
            refine(prior,Fit(out,key,args.exe.resolve()),args.extra)

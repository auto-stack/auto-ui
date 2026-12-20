"""Additional bounded search on the original AGE cameras, keeping the first search."""
from argparse import ArgumentParser
from pathlib import Path

from bake import AGE,write_json
from face_v6_fit import Fit
from face_v6_views import KEYS
from mv_measure import read_json
from verify import require


def probes(key):
    # Relax the wing to avoid fitting the lip at the expense of the nasal profile.
    for wing in (0.,.20,-.16):
        yield {"wing":wing}
    if key=="c":
        for length,projection,recess in ((.6,.25,.1),(1.25,.5,.28),(1.5,1.,.55),
                                         (1.23,.16,.8),(.7,-.42,1.12),(.66,1.55,1.24),
                                         (1.9,1.27,-.26),(2.2,.92,-.82)):
            yield dict(length=length,projection=projection,recess=recess,wing=.13,column=.28,cupid=.71,fullness=.68)
    elif key=="f1":
        for length,projection,recess in ((2.6,-2.12,.50),(2.8,-2.18,1.6),(2.92,-2.4,2.2),
                                          (3.1,-2.52,-.5),(3.1,-2.36,.34),(3.1,-2.6,-1.1)):
            yield dict(length=length,projection=projection,recess=recess,wing=.1,column=.28,cupid=.62,fullness=.35)
    else:
        for d in (-.3,.28):
            yield dict(wing=.07,delta=d)
            yield dict(wing=.17,delta=d,bias=.28)


def rank(item):
    return item["score"]+max(0.,max(item["nasal_curve_drift"].values())-.25)


def best(history):
    return min((x for x in history if "score" in x),key=rank)


def evaluate(case,history,tag,params):
    item=dict(trial=tag,parameters=params)
    history.append(item)
    try:
        (value,_,metrics,drift),sha=case.trial(params,tag)
        item.update(score=value,metrics=metrics,nasal_curve_drift=drift,glb_sha256=sha)
        print(case.key,tag,round(value,2),round(metrics["midface"],2),round(max(drift.values()),2),flush=True)
    except ValueError as exc:
        item["rejected"]=str(exc)


def contact_search(case):
    """Try reduced upper and lower pad volume to stay clear of contact."""
    require(case.key=="c","Expected the long-nose study")
    log=read_json(case.trials/"profile.json")
    old=read_json(case.control)
    require(old["trial"]==log["winner"] and old["glb_sha256"]==best(log["attempts"])["glb_sha256"],
            "Stale contact search")
    history=[next(i for i in log["attempts"] if i["trial"]==old["trial"])]
    for i,(length,projection,recess) in enumerate([(1.,.63,.31),(1.,.70,.34),(.9,.78,.34),
        (.9,.78,.36),(.9,.78,.38),(.9,.78,.40),(.9,.78,.42),(.9,.78,.44),
        (1.,.88,.41),(1.,.88,.45),(1.,.88,.49),(1.,.88,.53)]):
        tag=f"s{i:02}"
        params=dict(old["parameters"],fullness=.30,lower=.46,cupid=.48,column=.22,
                    length=length,projection=projection,recess=recess)
        evaluate(case,history,tag,params)
    winner=best(history)
    write_json(case.trials/"contact.json",dict(winner=winner["trial"],attempts=history))
    pending=case.trials/"final.at"
    write_json(pending,dict(**case.identity,parameters=winner["parameters"],
        trial=winner["trial"],glb_sha256=winner["glb_sha256"]))
    pending.replace(case.control)
    print(case.key,"final",winner["trial"],flush=True)


def select(case,history):
    winner=best(history)
    if case.key=="c":
        # Narrow the subnasal search around the measured transition.
        for i,(length,projection,recess) in enumerate([(1.25,.50,.21),(1.25,.50,.26),(1.25,.50,.30),
                  (1.35,.87,.34),(1.35,.87,.39),(1.35,.87,.44),(1.35,.87,.49),
                  (1.56,1.14,.45),(1.56,1.14,.51),(1.56,1.14,.57),(1.56,1.14,.63),
                  (1.87,1.47,.61),(1.87,1.47,.69),(1.87,1.47,.76)]):
            params=dict(winner["parameters"],length=length,projection=projection,recess=recess)
            tag=f"r{i:02}"
            evaluate(case,history,tag,params)
        winner=best(history)
        write_json(case.trials/"profile.json",dict(winner=winner["trial"],attempts=history))
    old=read_json(case.trials/"initial.at")
    require(read_json(case.control)==old and all(old[k]==v for k,v in case.identity.items()),"Initial controls changed")
    pending=case.trials/"selected.at"
    write_json(pending,dict(**case.identity,parameters=winner["parameters"],
        trial=winner["trial"],glb_sha256=winner["glb_sha256"]))
    pending.replace(case.control)
    print(case.key,"selected",winner["trial"],flush=True)
    if case.key=="c":
        contact_search(case)


def polish(case):
    seed=read_json(case.trials/"search.json")
    first=next(x for x in seed["attempts"] if x["trial"]==seed["winner"])
    old=read_json(case.control)
    require(first["glb_sha256"]==old["glb_sha256"],"Run polish once after solve")
    if (case.trials/"polish.json").exists():
        return select(case,read_json(case.trials/"polish.json")["attempts"])
    history=[first]
    for i,update in enumerate(probes(case.key)):
        tag=f"p{i:02}"
        params=first["parameters"].copy()
        params["projection"]=min(2.5,max(-2.6,params["projection"]+update.pop("delta",0.)))
        params["recess"]=min(2.5,params["recess"]+update.pop("bias",0.))
        params.update(update)
        evaluate(case,history,tag,params)
    winner=best(history)
    write_json(case.trials/"polish.json",dict(winner=winner["trial"],attempts=history))
    write_json(case.trials/"initial.at",old)
    select(case,history)


if __name__=="__main__":
    cli=ArgumentParser(description=__doc__)
    cli.add_argument("root",type=Path)
    cli.add_argument("--exe",type=Path,default=AGE)
    cli.add_argument("--keys",nargs="+",choices=KEYS,default=KEYS)
    args=cli.parse_args()
    for key in args.keys:
        polish(Fit(args.root.resolve(),key,args.exe.resolve()))

"""Compile the V4 anatomical correction on top of a frozen V3 head, render and rank."""
from argparse import ArgumentParser
from hashlib import sha256
from pathlib import Path
import shutil
from statistics import fmean
import numpy as np
from scipy.optimize import lsq_linear

from bake import AGE, atom, call, write_json
from mv_measure import digest, read_json, rgb
from nose_anatomy import Anatomy,LIMITS
from nose_contours import compare,describe
from nose_fine import plate,SPEC
from nose_fit import CALIBRATE,FEATURES,observed
from nose_views import CENTRES,render,world,VIEWS
from nose_studies import capture
from verify import require
from verify_nose import inspect_mesh

PRIOR=Path(__file__).with_name("nose_v4.at")
FOCUS=PRIOR.with_name("nose_v4_refine.at")
KEYS=(*CENTRES,"a","b","c")
PHASES=("before","after")


def prepare(root,key,exe):
    original=root.parent/"nose-v3"
    if key in CENTRES:
        render(root,key,"before",exe,previous=original)
    else:
        path=original/"studies"/"detail"/(key+".glb")
        actor=read_json(SPEC)[key]["actor"]
        capture(root,root/"studies"/"detail",key,actor,path.read_bytes(),exe)
    folder=root/"before" if key in CENTRES else root/"studies"/"detail"
    prior=original/"after" if key in CENTRES else original/"studies"/"detail"
    names=VIEWS if key in CENTRES else VIEWS[:6]
    same=sum(digest(folder/key/(v+".png"))==digest(prior/key/(v+".png")) for v in names)
    print(key,"prior engine identical PNGs",same,"/",len(names),flush=True)


class Case:
    def __init__(self,root,key,exe):
        self.root,self.key,self.exe=root,key,exe
        self.person=key in CENTRES
        self.prior=read_json(PRIOR)
        self.opts=self.prior["optics"]
        if self.person:
            self.prior.update(read_json(FOCUS))
        self.v3=root.parent/"nose-v3"
        if self.person:
            self.actor=key
            self.label=key.upper()
            self.original=root/"before"
            self.source=self.v3/"after"
            self.destination=root/"after"
            self.control=root/"controls"/(key+".at")
            self.ref=root/"refs"/(key+".png")
        else:
            sample=read_json(SPEC)[key]
            self.actor,self.label=sample["actor"],sample["label"]
            self.original=root/"studies"/"detail"
            self.source=self.v3/"studies"/"detail"
            self.destination=root/"studies"/"param"
            self.control=root/"studies"/(key+".at")
            self.ref=root/"studies"/(key+".png")
        self.trials=root/"trials"/key
        glb=self.original/(key+".glb")
        require(digest(glb)==digest(self.source/glb.name) and
                digest(self.ref)==digest(self.v3/self.ref.relative_to(root)),"Unpaired V3 inputs")
        path=root/"inputs"/key/"before"/(self.actor+".glb")
        path.parent.mkdir(exist_ok=True,parents=True)
        if not path.exists():
            shutil.copyfile(glb,path)
        require(digest(glb)==digest(path),"Wrong study chart")
        self.chart=Anatomy(path.parent.parent,self.actor,root.parent/"nose-v1")
        self.goal,self.target=plate(self.ref)
        self.active=[v for v in CALIBRATE if self.target[v]["ok"]]
        require(len(self.active)>=3,"Not enough observations")
        self.orig_geom=self.chart.stats({})
        self.base=self.measure(self.original,key,strict=False)[0]
        # Score only views that can be paired with the frozen baseline.
        # A candidate must pass every one of those views, even after refinement.
        self.active=[v for v in self.active if v in self.base]
        require(len(self.active)>=(4 if self.person else 3),"Insufficient paired observations")

    def measure(self,folder,key,strict=True):
        obs=observed(folder,key,self.active)
        output,vector={},[]
        for v in self.active:
            c=describe(rgb(folder/key/(v+".png")),v)
            q=compare(self.target[v],c)
            if not q["ok"] or not obs[v]["ok"] or not self.goal[v]["ok"]:
                if strict:
                    raise ValueError("No stable reading in "+v)
                continue
            a,b=self.goal[v]["features"],obs[v]["features"]
            ratios=np.array([100.*(b[name]-a[name]) for name in FEATURES[v]])
            curve=100.*(np.array(c["curve"])-np.array(self.target[v]["curve"])).ravel()
            vector.extend([ratios/np.sqrt(len(ratios)),1.72*curve/np.sqrt(len(curve))])
            if v=="profile":
                vector.append(.27*(np.array(c["turns_deg"])-self.target[v]["turns_deg"])/np.sqrt(7.))
            else:
                vector.append(.08*np.array([b.get(k,a.get(k,0))-a.get(k,0) if k in a else 0
                                            for k in ("tilt_l","tilt_r")]))
            output[v]=dict(ratio=fmean(abs(ratios)),curve=fmean(abs(curve)),turn=q.get("curvature_deg",0.))
        return output,np.concatenate(vector)

    def provenance(self):
        return dict(version=4,actor=self.actor,label=self.label,source_sha256=sha256(self.chart.original).hexdigest(),
                    renderer_sha256=digest(self.exe),scene_sha256=digest(self.original/(self.key+".age3d.at")),
                    reference_sha256=digest(self.ref),prior_sha256=digest(PRIOR),
                    chart_sha256=self.chart.chart_sha256,
                    **({"focus_sha256":digest(FOCUS)} if self.person else {}))

    def score(self,errors,geometry):
        require(set(errors)==set(self.active),"Incomplete trial")
        opening=geometry["projected"]["profile"]["visible_mm2"]
        old=self.orig_geom["mean_edge_mm"]
        require(geometry["min_edge_mm"]>.48 and geometry["mean_edge_mm"]>=old-.015
                and geometry["separation_mm"]>3.5,"Aperture clearance")
        # Structural targets are small engineering margins on this mesh.
        guard=0.
        if self.person:
            # Preserve the V3 likeness while increasing the edge support.
            for field in ("ratio","curve"):
                guard+=1.7*max(0.,fmean(e[field] for e in errors.values())-
                               fmean(e[field] for e in self.base.values()))
        return float(guard+fmean(e["ratio"]+1.72*e["curve"]+.27*e["turn"] for e in errors.values())+
                     max(0.,old+.08-geometry["mean_edge_mm"])*3.+
                     max(0.,self.orig_geom["projected"]["profile"]["visible_mm2"]-opening)*.35)

    def trial(self,c,folder,skin):
        glb=self.chart.glb(c,skin)
        folder.mkdir(parents=True,exist_ok=False)
        name=self.actor
        file=folder/(name+".glb")
        file.write_bytes(glb)
        shutil.copyfile(self.original/"stage.age3d.at",folder/"stage.age3d.at")
        s=world(self.root.parent/"multiview",name)
        s["shots"]=[shot for shot in s["shots"] if shot["name"] in CALIBRATE]
        atom(self.exe,folder,name,s)
        try:
            report=call(self.exe,folder,"check",name+".age3d.at",folder/name,"--ssaa",2)
        except RuntimeError:
            pending=folder/name/"report.json"
            if not pending.exists() or read_json(pending).get("status")!="pending":
                raise
            (folder/name).rename(folder/"interrupted")
            report=call(self.exe,folder,"check",name+".age3d.at",folder/name,"--ssaa",2)
        require(report["passed"] and tuple(d["name"] for d in report["shots"])==CALIBRATE,"Trial camera")
        return digest(file)

    def search(self,cache=None):
        require(not self.control.exists() and not self.trials.exists(),"Preserving old V4 run")
        samples=[]
        attempts=[]
        def evaluate(parameters):
            tag=f"{len(attempts):02}"
            folder=self.trials/tag
            c={k:round(float(np.clip(parameters.get(k,0.),*limits)),7)for k,limits in LIMITS.items()}
            try:
                cached=cache/self.key/tag if cache else None
                if cached and (cached/self.actor/"report.json").exists():
                    digest_glb=sha256(self.chart.glb(c,self.opts)).hexdigest()
                    prior=read_json(cached.parent/"search.json")["attempts"][len(attempts)]
                    verify=read_json(cached/self.actor/"report.json")
                    require(digest(cached/(self.actor+".glb"))==digest_glb==prior["glb_sha256"]
                            and prior["parameters"]==c and verify["passed"] and
                            digest(self.exe)==read_json(cache.parent/"controls"/(self.key+".at"))["renderer_sha256"],
                            "Cached trial input mismatch")
                    shutil.copytree(cached,folder)
                else:
                    digest_glb=self.trial(c,folder,self.opts)
                errors,residual=self.measure(folder,self.actor)
                geometry=self.chart.stats(c)
                score=self.score(errors,geometry)
                if cached and (cached/self.actor/"report.json").exists():
                    require(errors==prior["errors"] and score==prior["score"],"Cached trial measurements drifted")
                item=dict(trial=tag,score=score,errors=errors,parameters=c,
                          geometry=geometry,glb_sha256=digest_glb)
                samples.append((item,residual))
                attempts.append(item)
                print(self.key,tag,round(score,3),[round(q["ratio"],2) for q in errors.values()],flush=True)
            except ValueError as e:
                attempts.append(dict(trial=tag,parameters=c,rejected=str(e)))
                print(self.key,tag,"excluded",e,flush=True)
        center=self.prior["settings"][self.key]
        for probe in [{},*self.prior["probes"]]:
            evaluate({k:center.get(k,0.)+probe.get(k,0.) for k in LIMITS})
        if len(samples)<2 or any(self.target[v]["ok"] and v not in self.base for v in CALIBRATE):
            for scale in [.7,.4,.15]:
                evaluate({k:v*scale for k,v in center.items()})
        require(len(samples)>=1,"No measurable trial")
        for step in self.prior["refine"]:
            best=min(samples,key=lambda it:it[0]["score"])
            other=[sample for sample in samples if sample is not best]
            if not other:
                break
            A=np.column_stack([v-best[1] for _,v in other])
            n=len(other)
            weights=lsq_linear(np.vstack([A,.58*np.eye(n)]),np.r_[-best[1],np.zeros(n)],bounds=(-.82,.82))
            require(weights.success,"Local fit did not converge")
            base=best[0]["parameters"]
            evaluate({k:x+step*sum(w*(it["parameters"][k]-x) for w,(it,_) in zip(weights.x,other))
                      for k,x in base.items()})
        if self.person:
            best=min(samples,key=lambda it:it[0]["score"])[0]
            def mean(item,field):
                return fmean(x[field] for x in item.values())
            if any(mean(best["errors"],k)>mean(self.base,k) for k in ("ratio","curve")):
                # Explore the front of the trade-off between preserving the
                # contour and preserving aperture proportions. Keep the entire
                # search trace. Only replace a result if the same score improves.
                sharp=min(samples,key=lambda it:mean(it[0]["errors"],"curve"))[0]
                for alpha,depth,opening,side,rotation in (
                    (.45,.10,.009,-.015,0.),(.65,.13,.014,.024,-.03),
                    (.85,.17,.021,.035,-.06),(1.,.20,.023,.025,.05),
                    (.25,.05,.013,.022,-.025),(.65,.14,.026,.042,-.075),
                    (.55,.09,.0,-.08,.06),(.82,.19,.009,-.02,.13),
                    (.52,.16,.011,.036,-.15),(.95,.235,.028,.051,-.05)):
                    step=dict(length=depth,aperture=opening,spacing=side,oblique=rotation)
                    evaluate({k:(1-alpha)*x+alpha*sharp["parameters"][k]+step.get(k,0.)
                              for k,x in best["parameters"].items()})
        for record,_ in sorted(samples,key=lambda it:it[0]["score"]):
            try:
                check=inspect_mesh(self.trials/record["trial"]/(self.actor+".glb"))
                break
            except ValueError as e:
                record.update(rejected=str(e))
                record.pop("score")
        else:
            raise ValueError("No valid V4 model")
        write_json(self.trials/"search.json",dict(attempts=attempts,winner=record["trial"],before=self.base))
        self.control.parent.mkdir(exist_ok=True)
        write_json(self.control,dict(**self.provenance(),parameters=record["parameters"],optics=self.opts,
                                     trial=record["trial"],glb_sha256=record["glb_sha256"]))
        print(self.key,"selected",record["trial"],"triangles",check["local"]["triangles"],flush=True)

    def replay(self):
        rec=read_json(self.control)
        require(all(rec[k]==v for k,v in self.provenance().items()),"Changed input")
        data=self.chart.glb(rec["parameters"],rec["optics"])
        require(sha256(data).hexdigest()==rec["glb_sha256"],"Frozen shape drift")
        if self.person:
            self.destination.mkdir(exist_ok=True)
            with (self.destination/(self.key+".glb")).open("xb") as f:
                f.write(data)
            render(self.root,self.key,"after",self.exe)
        else:
            capture(self.root,self.destination,self.key,self.actor,data,self.exe)
        require(digest(self.destination/(self.key+".age3d.at"))==rec["scene_sha256"],"Changed studio")
        print(self.key,"replayed",flush=True)


if __name__=="__main__":
    cli=ArgumentParser(description=__doc__)
    cli.add_argument("root",type=Path)
    cli.add_argument("phase",choices=("before","search","replay","both","all"))
    cli.add_argument("--keys",nargs="+",choices=KEYS,default=list(KEYS))
    cli.add_argument("--exe",type=Path,default=AGE)
    cli.add_argument("--cache",type=Path,help="Optional prior adult trials directory for verified reuse")
    args=cli.parse_args()
    target,exe=args.root.resolve(),args.exe.resolve()
    for key in args.keys:
        if args.phase in ("before","all"):
            prepare(target,key,exe)
        if args.phase!="before":
            case=Case(target,key,exe)
            if args.phase in ("both","search","all"):
                case.search(args.cache.resolve() if args.cache and case.person else None)
            if args.phase in ("both","replay","all"):
                case.replay()

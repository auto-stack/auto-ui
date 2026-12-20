"""V5 predeclared, independent scan experiments on the V4 recipient charts.

Fit each test identity *after* freezing both bases. Test wings are defined in
the rough input frame, before any rigid fit. Never pass an all-surface
symmetry registration (e.g. nose_scan.orient) as the source of a wing fold.
Recovered coefficients are local to the evaluation and never retrain a basis.
"""
from argparse import ArgumentParser
from hashlib import sha256
import json
from pathlib import Path

import numpy as np
from scipy.optimize import lsq_linear
from scipy.spatial import cKDTree
from scipy.spatial.transform import Rotation

from bake import write_json
from mv_measure import digest, read_json
from nose_anatomy import Anatomy, LIMITS
from nose_donors import SAMPLES
from nose_scan import project
from surface import normals
from verify import require


ADULTS = ("f1", "m1")
FOLDS = ("neg", "pos", "both", "all")
BOX = ((8., 18.), (-10., 1.))
BUFFER = 1.5
STEPS = 6
WARM = 2


def protocol():
    return dict(
        units="model mm, AST-Face vertices at one common x100 scale, no measured per-person scale",
        scan_frame="coarse, tip-centred, +Y up, +Z anterior; no symmetry ICP",
        folds=list(FOLDS), wing_abs_x_y=BOX, excluded_margin_mm=BUFFER,
        scope="V4 neutral welded recipient exterior, no inner-wall or screen-space claim",
        registration="rigid only, pose shared across both basis fits within a fold",
        metric="scan vertices to closest recipient exterior triangle, weighted by source area",
        all="direct reconstruction on a new identity, not held-out spatial prediction",
        wings="neg and pos withhold one wing; both withholds both wings together",
        warm_steps=WARM,fit_steps=STEPS, coefficient_limit=2.5, low_axes=list(LIMITS),
        tuning="no test inputs used for basis training, hyperparameters or model selection")


def wing(p, fold, margin=0.):
    require(fold in FOLDS, "Unknown fold")
    x,y = p[:,:2].T
    if fold == "all":
        return np.zeros(len(p), bool)
    r = -x if fold=="neg" else x if fold=="pos" else abs(x)
    return ((r>=BOX[0][0]-margin)&(r<=BOX[0][1]+margin)&
            (y>=BOX[1][0]-margin)&(y<=BOX[1][1]+margin))


def region(p):
    x,y,z = p.T
    return (abs(x)<=18.) & (y>=-10.) & (y<=16.) & (z>=-25.) & (z<=5.)


def areas(p,tri):
    a,b,c = p[tri].transpose(1,0,2)
    area = np.linalg.norm(np.cross(b-a,c-a), axis=1)/6.
    return np.bincount(tri.ravel(), np.repeat(area,3), minlength=len(p))


def observed(points, faces, fold):
    # No normals, weights, origin or other statistics from excluded vertices.
    # Reject triangles crossing the buffer even if all their corners are outside.
    allowed = ~wing(points,fold,BUFFER)
    tri = faces[allowed[faces].all(1)]
    if fold!="all":
        xyz = points[tri]
        for sign in ((-1,1) if fold=="both" else (-1,) if fold=="neg" else (1,)):
            x,y = sign*xyz[:,:,0],xyz[:,:,1]
            overlap = ((x.min(1)<=BOX[0][1]+BUFFER)&(x.max(1)>=BOX[0][0]-BUFFER)&
                       (y.min(1)<=BOX[1][1]+BUFFER)&(y.max(1)>=BOX[1][0]-BUFFER))
            tri,xyz = tri[~overlap],xyz[~overlap]
    ids,index = np.unique(tri.ravel(),return_inverse=True)
    p,f = points[ids],index.reshape(-1,3)
    n,w = normals(p,f),areas(p,f)
    m = region(p)&(n[:,2]>-.15)&(w>1.e-9)
    require(m.sum()>=40 and w[m].sum()>55., "Insufficient observed nasal surface")
    return p[m],n[m],w[m],ids[m]


def exterior(chart,fold):
    ok=(chart.interior<.50)&~wing(chart.p,fold)
    tri=chart.tri[ok[chart.tri].all(1)]
    require(len(tri)>0,"Empty chart exterior")
    return tri


def rigid(p,n,w,target,faces):
    """Point-to-plane ICP. No anisotropic scale or alignment of the test patch."""
    rot=Rotation.identity()
    t=np.zeros(3)
    for _ in range(12):
        u=rot.apply(p)+t
        q,dirs,_ = project(target,faces,u)
        dist=np.linalg.norm(q-u,axis=1)
        confidence=np.clip((rot.apply(n)*dirs).sum(1),0.,1.)
        weight=np.sqrt(w*confidence/(1.+(dist/3.)**2))
        require((weight>0.).sum()>=25, "Not enough correspondences")
        A=np.column_stack([np.cross(u,dirs),dirs])
        rhs=((q-u)*dirs).sum(1)
        # A weak absolute prior keeps missing wings from turning into a large
        # compensating yaw or pitch. The tip origin is known in both frames.
        prior=np.array([64.]*3+[9.]*3)
        x=np.linalg.lstsq(np.vstack([A*weight[:,None],np.diag(prior)]),
                          np.r_[rhs*weight,-prior*np.r_[rot.as_rotvec(),t]],rcond=None)[0]
        step=Rotation.from_rotvec(x[:3])
        rot=step*rot
        t=step.apply(t)+x[3:]
    require(rot.magnitude()<.8 and np.linalg.norm(t)<12., "Invalid rough orientation")
    return rot,t


def barycentric(p,q):
    """Weights in the recipient triangle. q is its closest point."""
    a,b,c = p.transpose(1,0,2)
    h=np.cross(b-a,c-a)
    norm=np.maximum((h*h).sum(1),1.e-18)
    y=(np.cross(q-a,c-a)*h).sum(1)/norm
    z=(np.cross(b-a,q-a)*h).sum(1)/norm
    return np.column_stack([1.-y-z,y,z])


def exact_distance(p,faces,queries):
    """Broad phase with a nearest-vertex upper bound, then exact triangle distance.

    The fitting shortlist in nose_scan.project is deliberately not used to score.
    """
    tri=p[faces]
    centers=tri.mean(1)
    radii=np.linalg.norm(tri-centers[:,None,:],axis=2).max(1)
    upper=cKDTree(p[np.unique(faces)]).query(queries)[0]+1.e-8
    tree=cKDTree(centers)
    groups=tree.query_ball_point(queries,upper+radii.max())
    counts=np.asarray([len(g) for g in groups])
    require((counts>0).all(),"Missing triangle candidate")
    row=np.repeat(np.arange(len(groups)),counts)
    col=np.concatenate(groups).astype(int,copy=False)
    keep=np.linalg.norm(centers[col]-queries[row],axis=1)<=upper[row]+radii[col]
    row,col=row[keep],col[keep]
    q=queries[row]
    a,b,c = tri[col].transpose(1,0,2)
    dot=lambda x,y: np.sum(x*y,1)
    h=np.cross(b-a,c-a)
    nn=dot(h,h)
    inside=nn>1.e-18
    best=np.full(len(q),np.inf)
    for s,e in ((a,b),(b,c),(c,a)):
        d=e-s
        inside&=dot(h,np.cross(d,q-s))>=0
        t=np.clip(dot(d,q-s)/np.maximum(dot(d,d),1.e-18),0.,1.)
        off=q-s-d*t[:,None]
        best=np.minimum(best,dot(off,off))
    best[inside]=dot(h,q-a)[inside]**2/nn[inside]
    result=np.full(len(queries),np.inf)
    np.minimum.at(result,row,best)
    result=np.sqrt(result)
    require((result<=upper+1.e-7).all(),"Nearest surface bound")
    return result


def viable(chart,delta):
    """Use only recipient geometry for the trust region, including expression normals."""
    if not np.isfinite(delta).all() or np.linalg.norm(delta,axis=1).max()>=4.25:
        return False
    moving=chart.locked>0.
    for d,old in zip((0.,*chart.morph),chart.n0):
        n=normals(chart.p+d+delta,chart.tri)
        if np.any((n*old).sum(1)[moving]<.25):
            return False
    a,b,c=chart.p[chart.tri].transpose(1,0,2)
    x,y,z=(chart.p+delta)[chart.tri].transpose(1,0,2)
    before=np.cross(b-a,c-a)
    after=np.cross(y-x,z-x)
    return bool(np.all((before*after).sum(1)>=.01*(before*before).sum(1)))


def apply_fit(chart,high,fit):
    """Reconstruct the welded displacement in mm from one low or high fit record."""
    params=fit["parameters"]
    coeff=np.asarray(params["residual"],float)
    require(set(params)==set(LIMITS)|{"residual"} and coeff.shape in ((0,),(high.shape[-1],))
            and np.all(np.abs(coeff)<=2.5), "Invalid holdout coefficients")
    delta=chart.offset({k:params[k] for k in LIMITS})
    if coeff.size:
        delta+=high@coeff
    require(viable(chart,delta),"Invalid holdout shape")
    return delta


def fit(chart,fields,faces,pts,n,w,start=None):
    count=fields.shape[-1]
    extra=count-len(LIMITS)
    lo,hi=np.array(list(LIMITS.values())).T
    lo=np.r_[lo,np.full(extra,-2.5)]
    hi=np.r_[hi,np.full(extra,2.5)]
    penalty=np.r_[1.35/np.maximum(-lo[:len(LIMITS)],hi[:len(LIMITS)]),np.full(extra,1.25)]
    coef=np.zeros(count)
    if start is not None:
        coef[:len(LIMITS)]=start
    steps=[]
    for _ in range(WARM if start is None else STEPS):
        model=chart.p+fields@coef
        q,dirs,index=project(model,faces,pts)
        vertices=faces[index]
        bary=barycentric(model[vertices],q)
        d=np.linalg.norm(q-pts,axis=1)
        confidence=np.clip((n*dirs).sum(1),0.,1.)
        weight=np.sqrt(w*confidence/(1.+(d/2.5)**2))
        A=np.einsum("na,nabk,nb->nk",bary,fields[vertices],dirs,optimize=True)
        b=((pts-q)*dirs).sum(1)+A@coef
        # Bound-constrained, regularized least squares with the same fitting
        # schedule and controls in both models. No choice uses hidden errors.
        result=lsq_linear(np.vstack([A*weight[:,None],np.diag(penalty)]),
                          np.r_[b*weight,np.zeros(count)],bounds=(lo,hi),method="bvls")
        require(result.success,"No holdout fit solution")
        for fraction in (1.,.5,.25,.125,.0625,.03125,0.):
            trial=np.clip(coef+fraction*(result.x-coef),lo,hi)
            low_delta=fields[:,:,:len(LIMITS)]@trial[:len(LIMITS)]
            if np.linalg.norm(low_delta,axis=1).max()<4.25 and viable(chart,fields@trial):
                coef=trial
                steps.append(fraction)
                break
        else:
            raise ValueError("Invalid recipient rest chart")
        if fraction==0.:
            break
    if start is None:
        return .70*coef
    parameters={k:float(x) for k,x in zip(LIMITS,coef)}
    parameters["residual"]=coef[len(LIMITS):].tolist()
    record=dict(parameters=parameters,step_fractions=steps,
                active_limits=int(np.sum(np.isclose(coef,lo)|np.isclose(coef,hi))))
    delta=apply_fit(chart,fields[:,:,len(LIMITS):],record)
    record["peak_mm"]=float(np.linalg.norm(delta,axis=1).max())
    record["delta_sha256"]=sha256(delta.astype("<f8").tobytes()).hexdigest()
    return record,delta

def metrics(d,w):
    return dict(n=len(d),area_mm2=float(w.sum()),area_rms_mm=float(np.average(d*d,weights=w)**.5),
                median_mm=float(np.median(d)),p95_mm=float(np.percentile(d,95)),
                max_mm=float(d.max()),within_1mm_area_fraction=float(np.average(d<=1.,weights=w)),
                distance_mm=np.round(d,7).tolist())


def evaluate(chart,high,sample,folds=FOLDS):
    """Score one fixed scan without using its test points to choose coefficients."""
    raw,faces,meta=sample
    p,f=np.asarray(raw,float),np.asarray(faces)
    require(p.ndim==2 and p.shape[1]==3 and np.isfinite(p).all() and f.ndim==2 and
            f.shape[1]==3 and f.dtype.kind in "iu" and len(f)>0 and f.min()>=0
            and f.max()<len(p),"Invalid independent scan")
    require(high.ndim==3 and high.shape[:2]==chart.p.shape and high.shape[2]>0 and
            np.isfinite(high).all(),"Invalid high-dimensional axes")
    low=np.stack([chart.axes[k] for k in LIMITS],axis=-1)
    combined=np.concatenate([low,high],axis=2)
    scoring=exterior(chart,"all")
    results={}
    for fold in folds:
        observed_p,observed_n,observed_w,ids=observed(p,f,fold)
        available=exterior(chart,fold)
        R,t=rigid(observed_p,observed_n,observed_w,chart.p,available)
        train=R.apply(observed_p)+t
        records={"neutral":({},np.zeros_like(chart.p))}
        start=fit(chart,low,available,train,R.apply(observed_n),observed_w)
        for name,fields in (("low",low),("high",combined)):
            records[name]=fit(chart,fields,available,train,R.apply(observed_n),observed_w,start)
        # No selection, optimization or alignment after this point in the fold.
        if fold=="all":
            test,weights=ids,observed_w
        else:
            full_weights=areas(p,f)
            test=np.flatnonzero(wing(p,fold)&region(p)&(full_weights>1.e-9)&(normals(p,f)[:,2]>-.15))
            require(len(test)>=6 and not np.intersect1d(test,ids).size,"Missing or leaked evaluation patch")
            weights=full_weights[test]
        target=R.apply(p[test])+t
        report=dict(rotation_rad=R.as_rotvec().tolist(),shift_mm=t.tolist(),warm_coefficients=start.tolist(),
                    model_fit_triangles=len(available),train_ids=ids.tolist(),score_ids=test.tolist(),
                    weights_mm2=np.round(weights,7).tolist())
        for name,(rec,delta) in records.items():
            rec["metrics"]=metrics(exact_distance(chart.p+delta,scoring,target),weights)
            report[name]=rec
        results[fold]=report
    return dict(source=meta,folds=results,mesh_sha256=sha256(
        p.astype("<f8").tobytes()+f.astype("<i8").tobytes()).hexdigest())


def independent(training,scans):
    def identity(key):
        # Different HSR poses still refer to a single identity.
        return str(key).strip().casefold().split("-body-")[0]
    known={identity(k) for k in (*training,*SAMPLES,"artec")}
    seen=set()
    fingerprints=set()
    require(len(scans)>=2 and all(known),"Need two unseen identities")
    for key,(p,tri,meta) in scans.items():
        name=identity(key)
        require(name and name==identity(meta["id"]) and name not in known|seen,
                "Duplicate or training identity "+key)
        body=sha256(p.astype("<f8").tobytes()+tri.astype("<i8").tobytes()).hexdigest()
        require(body not in fingerprints,"Duplicated held-out mesh")
        seen.add(name)
        fingerprints.add(body)


def summarize(cases):
    result={}
    for fold in FOLDS:
        samples=[item["folds"][fold] for actor in cases.values() for item in actor.values()]
        scores={n:np.array([row[n]["metrics"]["area_rms_mm"] for row in samples])
                for n in ("neutral","low","high")}
        result[fold]=dict(pairs=len(samples),
                          mean_area_rms_mm={k:float(v.mean()) for k,v in scores.items()},
                          improved_pairs=int((scores["high"]<scores["low"]).sum()),
                          worse_pairs=int((scores["high"]>scores["low"]).sum()))
    return result


def load_basis(root,key):
    path=root/"basis"/(key+".npz")
    with np.load(path,allow_pickle=False) as data:
        high=data["high"]
        chart_hash=str(data["chart_sha256"].item())
        train=data["train_ids"].astype(str).tolist()
    require(isinstance(train,list) and len(train)>0 and all(isinstance(t,str) for t in train),
            "Missing training identity list")
    require(high.ndim==3 and high.dtype==np.float64 and high.shape[-1]>0 and
            np.isfinite(high).all(),"Unknown basis format")
    source=root/"inputs"/key/"before"/(key+".glb")
    require(digest(source)==digest(root.parent/"nose-v4-final"/"after"/source.name),
            "Held-out evaluation requires the frozen V4 charts")
    info=dict(train_ids=train,chart_sha256=chart_hash,basis_sha256=digest(path),
              input_sha256=digest(source),extra_modes=high.shape[-1])
    return high,info


def freeze(root):
    # Pin every input that determines the holdout rule before loading a scan.
    tools=Path(__file__).resolve().parent
    files=[Path(__file__).name,"nose_anatomy.py","nose_scan.py","nose_basis.py","nose_v5_basis.py",
           "nose_unseen.py","nose_soft.py","surface.py"]
    return dict(version=5,protocol=protocol(),code_sha256={k:digest(tools/k) for k in files},
                bases={key:load_basis(root,key)[1] for key in ADULTS})


def run(root,unseen_path):
    from nose_unseen import load_unseen
    root=Path(root).resolve()
    lock=root/"holdout-protocol.json"
    pinned=freeze(root)
    # JSON normalizes tuples to lists.
    require(read_json(lock)==json.loads(json.dumps(pinned)),"Holdout protocol drift")
    scans=load_unseen(Path(unseen_path))
    independent([k for b in pinned["bases"].values() for k in b["train_ids"]],scans)
    cases={}
    for key in ADULTS:
        chart=Anatomy(root/"inputs"/key,key,root.parent/"nose-v1")
        high,info=load_basis(root,key)
        require(chart.chart_sha256==info["chart_sha256"] and info==pinned["bases"][key],
                "Incorrect basis for holdout chart")
        cases[key]={}
        for name,sample in sorted(scans.items()):
            result=evaluate(chart,high,sample)
            cases[key][name]=result
            print(key,name,[(fold,*[round(data[v]["metrics"]["area_rms_mm"],3)
                                     for v in ("neutral","low","high")])
                            for fold,data in result["folds"].items()],flush=True)
    return dict(**pinned,holdout_ids=sorted(scans),protocol_sha256=digest(lock),
                cases=cases,summary=summarize(cases))


if __name__=="__main__":
    parser=ArgumentParser(description=__doc__)
    parser.add_argument("root",type=Path)
    parser.add_argument("--unseen",type=Path)
    mode=parser.add_mutually_exclusive_group()
    mode.add_argument("--freeze",action="store_true",help="Pin the protocol and bases without opening a scan")
    mode.add_argument("--write",action="store_true",help="Write independent test scores, no overwrite")
    args=parser.parse_args()
    root=args.root.resolve()
    if args.freeze:
        write_json(root/"holdout-protocol.json",freeze(root))
    else:
        dest=root/"holdout-local.json"
        report=run(root,args.unseen or root.parent/"nose-unseen")
        public={k:v for k,v in report.items() if k!="cases"}
        public["metrics"]={key:{name:{fold:{k:row[k]["metrics"] for k in ("neutral","low","high")}
                       for fold,row in sample["folds"].items()} for name,sample in group.items()}
                       for key,group in report["cases"].items()}
        if args.write:
            write_json(dest,report)
            write_json(root/"holdout.json",public)
        else:
            require(read_json(dest)==json.loads(json.dumps(report,allow_nan=False)),"Holdout replay drift")
            require(read_json(root/"holdout.json")==json.loads(json.dumps(public,allow_nan=False)),"Metrics drift")
        print(report["summary"])

"""Condition a dense midface model on sparse measurements. Train/test by identity."""
from argparse import ArgumentParser
from pathlib import Path

import numpy as np
from bake import write_json
from face_v6_donors import GROUPS,LANDMARKS as LM,MANIFEST_SHA256,load_pairs
from mv_measure import read_json,digest
from verify import require

REGIONS=("alar_base","fold","philtrum","upper_lip","cheek")
RADIUS=(4.1,7.,3.25,4.8,8.5)
DRIVERS=("tip","alar_outer_neg","alar_outer_pos","mouth_corner_neg","mouth_corner_pos",
         "inner_eye_neg","inner_eye_pos","outer_eye_neg","outer_eye_pos","lower_lip")
OBS=[LM[k] for k in DRIVERS]


def rigid(source,target):
    """Kabsch in row-vector convention, excluding scale and reflection."""
    a,b=source.mean(0),target.mean(0)
    u,s,vt=np.linalg.svd((source-a).T@(target-b))
    require(s[1]>1.e-6,"Collinear registration")
    R=u@np.diag([1.,1.,np.linalg.det(u@vt)])@vt
    return R,b-a@R


def window(mean):
    # Registration on upper forehead and superior bridge only.
    x,y,z=mean.T
    keep=(abs(x)<41)&(y>27)&(y<59)&(z>-42)
    require(keep.sum()>80,"Insufficient forehead")
    return keep


def partitions(mean):
    distance=lambda i:np.linalg.norm(mean-mean[LM[i]],axis=1)
    d=[]
    for name,r in zip(REGIONS,RADIUS):
        seeds=[k for k in LM if k==name or k.startswith(name+"_")]
        d.append(np.minimum.reduce([distance(k) for k in seeds])/r)
    d=np.stack(d)
    active=(d.min(0)<1.)&(np.minimum.reduce([distance(k) for k in DRIVERS])>1.6)
    region=np.where(active,d.argmin(0),-1)
    require(not active[OBS].any() and all((region==i).sum()>6 for i in range(len(d))),"Sparse or leaked region")
    return region


def align(p,q,template,stable):
    R,t=rigid(p[stable],template[stable])
    neutral=p@R+t
    Q,b=rigid(q[stable],neutral[stable])
    return neutral,q@Q+b-neutral


def reference(cases):
    template=np.mean([s[0] for s in cases.values()],0)
    stable=window(template)
    for _ in range(3):
        template=np.mean([align(p,q,template,stable)[0] for p,q,_,_ in cases.values()],0)
    return template,stable


def areas(p,f):
    a,b,c=p[f].transpose(1,0,2)
    w=np.linalg.norm(np.cross(b-a,c-a),axis=1)/6.
    return np.bincount(f.ravel(),np.repeat(w,3),minlength=len(p))


def regress(features,targets):
    """Ridge conditional mean, with 40 joint samples per neutral or motion fit."""
    require(len(features)==len(targets) and np.isfinite(features).all() and
            np.isfinite(targets).all(),"Nonfinite or mismatched training data")
    m=features.mean(0)
    scale=np.maximum(features.std(0),.42)
    A=(features-m)/scale
    mu=targets.mean(0)
    coef=np.linalg.solve(A.T@A+20.*np.eye(A.shape[1]),A.T@(targets-mu))
    return m,scale,mu,coef


def predict(model,x):
    m,scale,mu,coef=model
    return mu+np.clip((x-m)/scale,-3.,3.)@coef


def driver(points):
    return points[OBS].ravel()


def encode(data,template,stable):
    return np.array([align(p,q,template,stable) for p,q,_,_ in data.values()])


def train(folder):
    require(not set(GROUPS["train"])&set(GROUPS["test"]),"ID overlap")
    data=load_pairs(folder,"train")
    require(tuple(data)==GROUPS["train"],"Incomplete roster")
    template,mask=reference(data)
    region=partitions(template)
    require(not mask[region>=0].any(),"Registration uses a withheld location")
    values=encode(data,template,mask)
    base=values[:,0]
    move=values[:,1]
    # Global coupling of alar depth, oral width, cheek and philtrum.
    # Each vertex label is taken from the training mean, never from a test fit.
    params=dict(template=template,stable=mask,region=region,
                weights=areas(template,next(iter(data.values()))[2]))
    for name,field in (("neutral",base),("expression",move)):
        model=regress(np.stack([driver(x) for x in field]),field[:,region>=0].reshape(len(base),-1))
        for label,v in zip(("m","s","mu","coef"),model):
            params[name+"_"+label]=v
    motion={}
    for name,ids in LM.items():
        motion[name]=np.median(move[:,ids],axis=0).tolist()
    # Population-only, dimensionless descriptors. No donor geometry in a GLB.
    width=np.linalg.norm(base[:,LM["alar_outer_pos"]]-base[:,LM["alar_outer_neg"]],axis=1)
    span=np.linalg.norm(base[:,LM["mouth_corner_pos"]]-base[:,LM["mouth_corner_neg"]],axis=1)
    height=np.linalg.norm(base[:,LM["upper_lip"]]-base[:,LM["subnasale"]],axis=1)
    opening=np.linalg.norm(base[:,LM["cupid_pos"]]-base[:,LM["cupid_neg"]],axis=1)
    desc={k:np.percentile(x,[10,50,90]).tolist() for k,x in
          (("mouth_alar",span/width),("philtrum_alar",height/width),("cupid_alar",opening/width))}
    # Regional magnitudes avoid sign cancellation in asymmetric expressions.
    amp={name:float(np.median(np.linalg.norm(move[:,region==i],axis=2).mean(1)))
         for i,name in enumerate(REGIONS)}
    rig=dict(ratios=desc,median_motion=motion,motion_amplitude=amp,train_count=len(data))
    return params,rig


def evaluate(folder,params):
    samples=load_pairs(folder,"test")
    require(tuple(samples)==GROUPS["test"],"Incomplete test split")
    template,mask,region=params["template"],params["stable"],params["region"]
    data=encode(samples,template,mask)
    labels=region[region>=0]
    w=params["weights"][region>=0]
    terms={}
    for j,name in enumerate(("neutral","expression")):
        model=[params[name+"_"+label] for label in ("m","s","mu","coef")]
        target=data[:,j,region>=0,:]
        pred=np.array([predict(model,driver(x)) for x in data[:,j]]).reshape(target.shape)
        baseline=np.broadcast_to(model[2].reshape(target.shape[1:]),target.shape)
        table={}
        for i,key in enumerate((*REGIONS,"all")):
            take=labels==i if key!="all" else np.ones(len(labels),bool)
            def rms(p):
                d2=np.sum((p[:,take]-target[:,take])**2,axis=2)
                return np.sqrt(np.average(d2,axis=1,weights=w[take]))
            raw,final=rms(baseline),rms(pred)
            table[key]=dict(points=int(take.sum()),mean_model=float(raw.mean()),
                            linked=float(final.mean()),improved=int((final<raw).sum()),
                            before=raw.tolist(),after=final.tolist())
        terms[name]=table
    return terms


def protocol():
    return dict(train=GROUPS["train"],test=GROUPS["test"],drivers=DRIVERS,version=6,
                manifest=MANIFEST_SHA256,code=digest(__file__),loader=digest(Path(__file__).with_name("face_v6_donors.py")),
                units="nominal model mm. No per-subject rescaling.",
                regions=REGIONS,registration="forehead only",ridge=20.)


def run(folder,lab,action):
    params=lab/"field.npz"
    lock=lab/"protocol.json"
    if action=="train":
        lab.mkdir(exist_ok=True,parents=True)
        write_json(lock,protocol())
        model,summary=train(folder)
        with params.open("xb") as f:
            np.savez_compressed(f,**model)
        write_json(lab/"population.json",dict(**summary,sha256=digest(params)))
        print(summary["ratios"],summary["motion_amplitude"],flush=True)
        return
    import json
    require(read_json(lock)==json.loads(json.dumps(protocol())) and
            digest(params)==read_json(lab/"population.json")["sha256"],"Changed frozen basis or protocol")
    with np.load(params,allow_pickle=False) as model:
        evidence=evaluate(folder,dict(model))
    public=dict(protocol=read_json(lock),basis_sha256=digest(params),results=evidence)
    if action=="test":
        write_json(lab/"statistical.json",public)
    else:
        require(public==read_json(lab/"statistical.json"),"Changed measurements")
    print({k:values["all"] for k,values in evidence.items()})


if __name__=="__main__":
    cli=ArgumentParser(description=__doc__)
    cli.add_argument("lab",type=Path)
    cli.add_argument("action",choices=("train","test","verify"))
    args=cli.parse_args()
    run(args.lab.parent/"face-v6-donors",args.lab,args.action)

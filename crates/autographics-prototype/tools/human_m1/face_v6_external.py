"""External V6 geometric capability check, no individual meshes or coefficients exported.

V5 is the unmodified neutral head, not a newly fitted competitor. V6 controls
are estimated only on visible triangles using the V5 pose. Nominal distances
compare different identities. These numbers are not sensor accuracy.
"""
from argparse import ArgumentParser
from copy import copy
from pathlib import Path
import json

import numpy as np
from scipy.optimize import lsq_linear

from bake import write_json
from face_v6_model import BOUNDS, Midface, population_controls
from face_v6_scan import load_dense_scans, load_fisher_scans, load_scans
from mv_measure import digest, read_json
from nose_scan import project
from nose_v5_holdout import barycentric, exact_distance, rigid
from surface import normalize
from verify import require


CONTROLS=tuple(k for k in BOUNDS if k not in ("lift","purse","detail","contrast","bow"))
NAMES=("v5","v6_zero","v6_fit")
SPLIT=25.5
STEPS=6
POLICY=dict(
    version=6,units="nominal model mm",neutral_controls=list(CONTROLS),
    disclaimer="Different identities. V5 neutral is not refitted. This is a conditional V6 capacity test, not a version ranking.",
    mask="Bilateral in original nose-tip frame, before pose. Keep only triangles fully assigned to one side of the split.",
    observed_xyz=[[-39.,39.],[-41.,17.],[-41.,5.]],front_normal_min_z=-.10,
    hidden_abs_x=[18.,33.],hidden_y=[-26.,-12.],partition_x=SPLIT,training_margin=1.5,
    bins_xyz={"train":1.9,"score":.70},iterations=STEPS,registration="12-step V5 rigid ICP, no scaling",
    metric="source area quadrature to nearest V5/V6 triangle; all scored samples, no outlier removal",
    validation="same observed data, blocked facial strip and pose for all stages; no identity parameters saved")


def outside(tri,margin):
    """Reject all triangles whose XY bounds even touch either expanded hidden box."""
    (a,b),(c,d)=POLICY["hidden_abs_x"],POLICY["hidden_y"]
    lo,hi=tri[:,:,:2].min(1),tri[:,:,:2].max(1)
    hits_x=((lo[:,0]<=b+margin)&(hi[:,0]>=a-margin))|((lo[:,0]<=-a+margin)&(hi[:,0]>=-b-margin))
    return ~(hits_x & (lo[:,1]<=d+margin)&(hi[:,1]>=c-margin))


def bins(tri,spacing):
    """Triangle area quadrature, compressed into spatial cells without losing mass."""
    require(len(tri)>0 and spacing>0,"Empty external patch")
    u,v,w=tri.transpose(1,0,2)
    vec=.5*np.cross(v-u,w-u)
    area=np.linalg.norm(vec,axis=1)
    cent=(u+v+w)/3.
    _,idx=np.unique(np.floor(cent/spacing).astype(np.int32),axis=0,return_inverse=True)
    idx=idx.ravel()
    mass=np.bincount(idx,area)
    add=lambda x:np.column_stack([np.bincount(idx,k) for k in x.T])
    require(np.all(mass>0),"Degenerate external triangles")
    return add(cent*area[:,None])/mass[:,None],normalize(add(vec)),mass


def sample_surface(p,f):
    low,high=np.array(POLICY["observed_xyz"]).T
    valid=((p>=low)&(p<=high)).all(1)
    tri=p[f[valid[f].all(1)]]
    a,b,c=tri.transpose(1,0,2)
    v=np.cross(b-a,c-a)
    tri=tri[(np.linalg.norm(v,axis=1)>1.e-12)&(normalize(v)[:,2]>POLICY["front_normal_min_z"])]
    fit=outside(tri,POLICY["training_margin"])
    x,y=tri[:,:,0],tri[:,:,1]
    l,r=POLICY["hidden_abs_x"]
    low,high=POLICY["hidden_y"]
    score=((((x>=l)&(x<=r)).all(1)|((x<=-l)&(x>=-r)).all(1))&
           ((y>=low)&(y<=high)).all(1))
    require(not np.any(fit&score),"Leaked hidden triangles")
    require(score.sum()>=12 and fit.sum()>=100,"Insufficient facial surface")
    train=bins(tri[fit],POLICY["bins_xyz"]["train"])
    test=bins(tri[score],POLICY["bins_xyz"]["score"])
    return train,test,dict(observed_triangles=int(fit.sum()),hidden_triangles=int(score.sum()),
                           observed_cells=len(train[0]),hidden_cells=len(test[0]),
                           observed_area=float(train[2].sum()),hidden_area=float(test[2].sum()))


def params(v):
    result=dict.fromkeys(BOUNDS,0.)
    result.update(zip(CONTROLS,v.tolist()))
    return result


def subset(model,ids):
    """Midface displacement is vertex-local once the neutral guides are frozen."""
    view=copy(model)
    for name in ("a","x","y","z","sign","active","teeth"):
        setattr(view,name,getattr(model,name)[ids])
    view.guides={k:v[ids] for k,v in model.guides.items()}
    return view


def prepare(model):
    m=model.head&(abs(model.x)<4.)&(abs(model.y)<17.)
    tip=model.p[m][model.p[m,2].argmax()]
    p=model.p-tip
    valid=model.head&(abs(p[:,0])<=52.)&(p[:,1]>=-55.)&(p[:,1]<=29.)&(p[:,2]>-57.)
    full=model.f[valid[model.f].all(1)]
    ids,rev=np.unique(full.ravel(),return_inverse=True)
    p=p[ids]
    faces=rev.reshape(-1,3)
    open_f=faces[outside(p[faces],0.)]
    require(len(open_f)>1000,"Missing local head topology")
    return ids,p,faces,open_f


def solve(model,p,train_faces,xyz,normal,area):
    """Same regularized point-to-plane iterations for every scan and recipient."""
    limits=np.asarray([BOUNDS[k] for k in CONTROLS])
    lo,hi=limits.T
    prior=2.4/np.maximum(hi,-lo)
    v=np.zeros(len(CONTROLS))
    for _ in range(STEPS):
        delta=model.displacement(params(v))[0]
        surface=p+delta
        q,dirs,index=project(surface,train_faces,xyz)
        corners=train_faces[index]
        bary=barycentric(surface[corners],q)
        w=np.sqrt(area*np.clip((normal*dirs).sum(1),0.,1.)/
                  (1.+np.sum((q-xyz)**2,axis=1)/6.25))
        require(np.count_nonzero(w)>35,"Insufficient correspondences")
        A=[]
        # Evaluate finite differences only at the vertices used this round.
        ids,inv=np.unique(corners.ravel(),return_inverse=True)
        view=subset(model,ids)
        for j in range(len(v)):
            candidate=v.copy()
            step=.002 if v[j]+.002<=hi[j] else -.002
            candidate[j]+=step
            derivative=(view.displacement(params(candidate))[0]-delta[ids])/step
            A.append(np.einsum("ij,ijk,ik->i",bary,derivative[inv.reshape(-1,3)],dirs))
        A=np.column_stack(A)
        rhs=((xyz-q)*dirs).sum(1)+A@v
        out=lsq_linear(np.vstack([A*w[:,None],np.diag(prior)]),np.r_[rhs*w,np.zeros(len(v))],
                       bounds=(lo,hi),method="bvls")
        require(out.success,"External fit failed")
        v=np.clip(.75*out.x+.25*v,lo,hi)
    return params(v)


def measure(p,f,target,weight):
    distance=np.concatenate([exact_distance(p,f,block)
                             for block in np.array_split(target,1+len(target)//256)])
    return dict(n=len(distance),area=float(weight.sum()),
                area_rms_mm=float(np.sqrt(np.average(distance**2,weights=weight))),
                within_1mm_area_fraction=float(np.average(distance<=1.,weights=weight)),
                median_mm=float(np.median(distance)),p95_mm=float(np.percentile(distance,95)))


def compare(model,prepared,train,test):
    ids,p,faces,open_f=prepared
    view=subset(model,ids)
    xyz,n,area=train
    rot,shift=rigid(xyz,n,area,p,open_f)
    aligned=rot.apply(xyz)+shift
    selected=solve(view,p,open_f,aligned,rot.apply(n),area)
    delta=view.displacement(selected)[0]
    require(np.allclose(delta,model.displacement(selected)[0][ids],rtol=0.,atol=1.e-10),
            "Local fit differs from full displacement")
    zero=view.displacement(dict.fromkeys(BOUNDS,0.))[0]
    # First use of the withheld points. Do not recalibrate pose or select parameters.
    q,_,weights=test
    hidden=rot.apply(q)+shift
    near=np.abs(q[:,0])<SPLIT
    require(near.any() and (~near).any(),"Incomplete test region")
    regions=dict(observed=(aligned,area),hidden=(hidden,weights),
                 fold_band=(hidden[near],weights[near]),cheek_band=(hidden[~near],weights[~near]))
    stages={}
    for name,surface in zip(NAMES,(p,p+zero,p+delta)):
        stages[name]={k:measure(surface,faces,x,w) for k,(x,w) in regions.items()}
    return stages


def aggregate(cases):
    result={}
    for region in ("observed","hidden","fold_band","cheek_band"):
        rows=[r for item in cases.values() for r in item["recipients"].values()]
        errors={k:np.asarray([r[k][region]["area_rms_mm"] for r in rows]) for k in NAMES}
        result[region]=dict(pairs=len(rows),mean_area_rms_mm={k:float(v.mean())for k,v in errors.items()},
                            improved=int((errors["v6_fit"]<errors["v5"]).sum()),
                            worse=int((errors["v6_fit"]>errors["v5"]).sum()))
    return result


def protocol(lab):
    paths=[Path(__file__).with_name(name) for name in
           ("face_v6_external.py","face_v6_model.py","face_v6_scan.py","nose_scan.py",
            "nose_v5_holdout.py","surface.py")]
    paths.extend([lab/"population.json",*(lab.parent/"nose-v5-final"/"after"/(k+".glb")
                                          for k in ("f1","m1"))])
    return dict(policy=POLICY,inputs_sha256={p.name:digest(p)for p in paths})


def run(lab):
    lock=read_json(lab/"external-protocol.json")
    require(lock==protocol(lab),"External policy or input changed")
    path=lab.parent/"face-v6-scans"
    gain=population_controls(read_json(lab/"population.json"))
    charts={}
    for key in ("f1","m1"):
        model=Midface(lab.parent/"nose-v5-final"/"after"/(key+".glb"),key,gain)
        charts[key]=(model,prepare(model))
    groups={}
    for name,readers in (("thunk3d",(load_dense_scans,load_fisher_scans)),("hutubs",(load_scans,))):
        cases={}
        for sample,(p,f,meta) in (item for load in readers for item in load(path).items()):
            require(sample not in cases,"Duplicated external scan")
            train,test,info=sample_surface(p,f)
            recipients={}
            for key,(model,prepared) in charts.items():
                rec=compare(model,prepared,train,test)
                recipients[key]=rec
                print(sample,key,[[round(rec[k][r]["area_rms_mm"],3) for k in NAMES]
                                  for r in ("observed","hidden","fold_band","cheek_band")],flush=True)
            cases[sample]=dict(source={k:meta[k] for k in ("source","credit","license","units","sha256",
                                                           "source_faces","nose_density")},
                               sampling=info,recipients=recipients)
        groups[name]=dict(cases=cases,summary=aggregate(cases))
    require(protocol(lab)==lock,"External inputs changed during evaluation")
    return dict(**lock,groups=groups)


if __name__=="__main__":
    cli=ArgumentParser(description=__doc__)
    cli.add_argument("lab",type=Path)
    mode=cli.add_mutually_exclusive_group()
    mode.add_argument("--freeze",action="store_true")
    mode.add_argument("--write",action="store_true")
    args=cli.parse_args()
    lab=args.lab.resolve()
    if args.freeze:
        write_json(lab/"external-protocol.json",protocol(lab))
    else:
        output=lab/"external.json"
        result=run(lab)
        if args.write:
            write_json(output,result)
        else:
            require(read_json(output)==json.loads(json.dumps(result,allow_nan=False)),"External report changed")
        print("External evaluation complete",output)

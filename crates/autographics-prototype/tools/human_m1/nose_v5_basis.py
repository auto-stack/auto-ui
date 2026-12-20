"""Learn a local surface dictionary from the 11 original, frozen training scans.

Rows use V4's welded chart in mm. The last 24 fields act on the free margin,
where full body scans cannot reliably supervise the shape of the lining.
"""
from argparse import ArgumentParser
from pathlib import Path
from hashlib import sha256

import numpy as np
from scipy.sparse import diags
from scipy.sparse.linalg import splu

from bake import write_json
from mv_measure import digest,read_json
from nose_anatomy import Anatomy,LIMITS
from nose_donors import load_donors,SAMPLES
from nose_scan import orient,read_scan,register,project
from nose_v5_base import KEYS,setup
from surface import smooth,normalize
from verify import require

TRAIN=tuple(sorted([p[:7] for p in SAMPLES]+["artec"]))
# Nine overlapping support windows. X is signed so bilateral asymmetry survives.
REGIONS={"dorsum":(0,11,-5,7,8,9),"tip":(0,-1,-1,6,5,6),
         "column":(0,-6,-7,4,4,6)}
for name,x,y,z,w,h,d in (("dome",5,-2,-4,4,5,5),("wing",13,-5,-11,5,5,6),
                          ("root",17,-7,-16,4,4,5)):
    for sign,prefix in [(-1,"neg"),(1,"pos")]:
        REGIONS[prefix+"_"+name]=(sign*x,y,z,w,h,d)
K=6*(1+len(REGIONS))+24


def chart_for(root,key):
    actor,_=setup(root,key)
    return Anatomy(root/"inputs"/key,actor,root.parent/"nose-v1")


def donor_signals(chart,sources):
    require(tuple(sorted(sources))==TRAIN,"Only the original 11 training identities are allowed")
    x,n,ext=chart.p,chart.norm,chart.exterior
    valid=(ext>.06)&(chart.interior<.20)
    # Factor the same screened diffusion operator for every registered signal.
    # Propagate confidence and weighted height separately, including at gaps.
    L=chart.L.tocsc()
    S=(diags(1.+1.8*(1.-ext))+3.4*L.T@L).tocsc()
    solver=splu(S)
    data=[]
    info={}
    for name in TRAIN:
        scan,tri,m=sources[name]
        transformed,pose=register(scan,tri,x,n,ext>.38,population=True)
        q,ns,_=project(transformed,tri,x[valid])
        diff=q-x[valid]
        w=smooth(5.5,1.5,np.linalg.norm(diff,axis=1))*smooth(.14,.68,(ns*n[valid]).sum(1))
        require((w>.17).sum()>600,"Poor coverage "+name)
        signal=np.zeros((len(x),2))
        signal[valid,0]=w*3.5*np.tanh((diff*n[valid]).sum(1)/3.5)
        signal[valid,1]=w
        smoothed=solver.solve(signal)
        height=smoothed[:,0]/np.maximum(.35,smoothed[:,1])
        data.append(chart.diffuse(height,4)*ext*(1.-chart.interior))
        info[name]=dict(coverage=int((w>.17).sum()),pose=pose,
                        source=m.get("source",m.get("source_page","Artec Face")),
                        source_sha256=m.get("first_entry_sha256",m.get("sha256")))
    return np.stack(data),info


def local_pca(residual,area,window,count=6):
    """Dual, area-weighted PCA with deterministic signs and overlap taper."""
    X=(residual-residual.mean(0))*window
    val,U=np.linalg.eigh((X*area)@X.T)
    require(val[-count]>1.e-10*val[-1]>0.,"Degenerate training matrix")
    pcs=X.T@U[:,-count:][:,::-1]/np.sqrt(len(X)-1)
    peak=pcs[np.abs(pcs).argmax(0),np.arange(count)]
    pcs*=np.sign(peak)
    return pcs,float(val[-count:].sum()/val.sum())


def rim_fields(chart):
    # Compact, symmetric fields along 12 sectors of each actual ring.
    # Paired fields alter radial extent and lift independently.
    x=chart.p
    sides=chart.indices["lip"]
    centers=x[sides].mean(1)
    hand=(x[:,0]>=0).astype(int)
    uv=x-centers[hand]
    radial=normalize(uv*np.array([1.,.16,1.]))
    margin=smooth(.9,3.2,abs(x[:,0]))*chart.locked
    fields=[]
    for j in range(12):
        ref=x[sides[hand,j]]
        dist=((x-ref)**2).sum(1)
        weight=np.exp(-dist/6.1)*margin
        fields.extend([.33*weight[:,None]*radial,.30*weight[:,None]*np.array([0.,1.,0.])])
    return np.stack(fields,axis=-1)


def learn(chart,signals):
    # Remove the regularized projection on V4 before learning residuals.
    A=np.column_stack([(chart.axes[k]*chart.norm).sum(1) for k in LIMITS])
    w=chart.areas*chart.exterior*(1.-chart.interior)
    fit=np.linalg.solve(A.T@(w[:,None]*A)+np.eye(len(LIMITS))*2.,A.T@(w[:,None]*signals.T))
    residual=signals-(A@fit).T*chart.exterior
    windows=np.stack([np.exp(-.5*np.sum(((chart.p-r[:3])/r[3:])**2,axis=1)) for r in REGIONS.values()])
    windows/=np.maximum(.74,np.sqrt(np.sum(windows**2,axis=0)))
    fields=[]
    report={}
    for name,window in zip(["global",*REGIONS],[np.ones(len(chart.p)),*windows]):
        pcs,variance=local_pca(residual,w,window)
        # Modes are in local engineering units. Bound rare sharp scan noise
        # without claiming extra statistically independent donors.
        peak=np.max(np.abs(pcs),axis=0)
        pcs*=np.clip(peak,.16,.72)/peak
        fields.append(chart.norm[:,:,None]*pcs[:,None,:])
        report[name]=dict(variance=variance,peak_mm=np.max(abs(pcs),axis=0).tolist())
    high=np.concatenate([*fields,rim_fields(chart)],axis=2)
    require(high.shape==(len(chart.p),3,K) and np.isfinite(high).all(),"Invalid dictionary")
    gram=high.reshape(-1,K).T@high.reshape(-1,K)
    require(np.linalg.matrix_rank(gram)==K,"Linearly dependent shape controls")
    return high,report


def train(root,key,sources):
    chart=chart_for(root,key)
    dest=root/"basis"/(key+".npz")
    dest.parent.mkdir(parents=True,exist_ok=True)
    require(not dest.exists(),"Existing basis")
    signals,donors=donor_signals(chart,sources)
    high,regions=learn(chart,signals)
    with dest.open("xb") as stream:
        np.savez_compressed(stream,high=high,train_ids=np.array(TRAIN),chart_sha256=chart.chart_sha256)
    write_json(dest.with_suffix(".json"),dict(version=5,axes=K,semantic=list(LIMITS),
                regions=regions,train_ids=TRAIN,chart_sha256=chart.chart_sha256,
                source_sha256=sha256(chart.original).hexdigest(),basis_sha256=digest(dest),donors=donors))
    print(key,high.shape,dest.stat().st_size,flush=True)


def load(root,key,chart):
    path=root/"basis"/(key+".npz")
    meta=read_json(path.with_suffix(".json"))
    require(digest(path)==meta["basis_sha256"] and meta["source_sha256"]==sha256(chart.original).hexdigest(),
            "Basis digest mismatch")
    with np.load(path,allow_pickle=False) as data:
        require(str(data["chart_sha256"])==chart.chart_sha256 and tuple(data["train_ids"])==TRAIN,
                "Basis belongs to another head or split")
        high=data["high"]
    require(high.shape==(len(chart.p),3,K) and np.isfinite(high).all(),"Invalid basis")
    return high


if __name__=="__main__":
    cli=ArgumentParser(description=__doc__)
    cli.add_argument("root",type=Path)
    cli.add_argument("--keys",choices=KEYS,nargs="+",default=KEYS)
    args=cli.parse_args()
    root=args.root.resolve()
    sources=load_donors(root.parent/"nose-donors")
    sources["artec"]=orient(*read_scan(root.parent/"nose-scans"/"face-ply.zip"))
    for key in args.keys:
        train(root,key,sources)

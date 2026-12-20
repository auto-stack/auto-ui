"""V3 statistical nasal fields fitted in a welded, adult AGE surface chart."""
from hashlib import sha256
from pathlib import Path
from argparse import ArgumentParser
import json

import numpy as np
from scipy.sparse import diags, eye
from scipy.sparse.linalg import spsolve
from scipy.spatial import cKDTree

from bake import write_json
from mv_measure import digest, read_json
from nose_report import rowmap
from nose_scan import laplacian, project, register, orient, read_scan
from nose_soft import Model
from nose_topology import OUT, LIP, WALL, CAP, mirror
from nose_views import CENTRES
from surface import smooth
from verify import require

DONOR_CREDIT=("Statistical nasal surface adaptation in AGE. HSRD-100 by Digital Reality Lab "
              "(www.digitalrealitylab.com), https://huggingface.co/datasets/digitalrealitylab/HSRD-100 "
              "CC BY 4.0 https://creativecommons.org/licenses/by/4.0/ . Cropped, registered, projected "
              "and combined using PCA. Artec Face attribution above also applies to this basis.")


def fit_pca(matrix,maximum=6):
    """Dual PCA: avoid constructing a covariance matrix quadratic in vertices."""
    data=np.asarray(matrix,dtype=float)
    require(type(maximum) is int and maximum>0,"Invalid mode count")
    require(data.ndim==2 and len(data)>=3 and np.isfinite(data).all(),"Invalid donor matrix")
    center=data.mean(0)
    X=data-center
    values,U=np.linalg.eigh(X@X.T)
    vals=values[::-1].clip(0)
    require(vals[0]>1.e-10,"No donor variation")
    rank=int((vals>1.e-9*vals[0]).sum())
    n=min(maximum,rank,1+int(np.searchsorted(np.cumsum(vals),.97*vals.sum())))
    modes=(U[:,::-1][:,:n].T@X)/np.sqrt(len(data)-1)
    # Fix the sign ambiguity for deterministic coefficients.
    modes*=np.sign(modes[np.arange(n),abs(modes).argmax(1)])[:,None]
    return center,modes,dict(rank=rank,kept=n,variance_fractions=(vals[:n]/vals.sum()).tolist(),
                             retained=float(vals[:n].sum()/vals.sum()))


def leave_one_out(X):
    X=np.asarray(X,dtype=float)
    require(X.ndim==2 and len(X)>=4 and np.isfinite(X).all(),"At least four donors required")
    errors=[]
    for j,row in enumerate(X):
        mu,modes,_=fit_pca(np.delete(X,j,axis=0))
        target=row-mu
        z=(modes@target/np.sum(modes*modes,axis=1)).clip(-2.,2.)
        rms=lambda x:float(np.mean(x*x)**.5)
        errors.append([rms(target),rms(target-z@modes)])
    return errors


class Chart(Model):
    def __init__(self,root,key,control_root=None):
        self.root=Path(root).resolve()
        self.L,self.controls,self.rim=self.load_chart(self.root,key,control_root)
        self.scale=self.controls["spacing"]/9.
        self.indices={}
        for name,ids in dict(lip=LIP,outer=OUT,wall=WALL,cap=CAP).items():
            rows=rowmap()[np.stack([mirror()[ids],ids])]
            i=np.searchsorted(self.rows,rows)
            require(np.array_equal(self.rows[i],rows),"Unregistered HM08 landmarks")
            self.indices[name]=self.inv[i]
        self.chart_sha256=sha256(self.p.astype("<f8").tobytes()+self.tri.astype("<i8").tobytes()).hexdigest()
        self.mask=(self.locked>.65)&(abs(self.p[:,0])<22)&(self.p[:,1]>-13.)&(self.p[:,1]<19.)
        self.areas=np.zeros(len(self.p))
        a,b,c=self.p[self.tri].transpose(1,0,2)
        area=np.linalg.norm(np.cross(b-a,c-a),axis=1)/6.
        for ids in self.tri.T:
            np.add.at(self.areas,ids,area)

    def diffuse(self,x,n=5):
        for _ in range(n):
            x=.53*x+.47*(self.average@x)
        return x

    def correspondence(self,source):
        """Robust normal displacements. Closed lining/back-facing facets carry no evidence."""
        points,faces,about=source
        p,n=self.p,self.norm
        ext=self.exterior
        result,pose=register(points,faces,p,n,ext>.38,population=True)
        q,ns,ids=project(result,faces,p)
        d=np.linalg.norm(q-p,axis=1)
        trust=ext*smooth(6.2,2.,d)*smooth(.16,.65,(n*ns).sum(1))
        observed=trust>.17
        require(observed.sum()>650 and len(np.unique(ids[observed]))>=80,"Insufficient nasal coverage")
        w=diags(trust)
        stiffness=self.L.T@self.L
        # Tikhonov regularization, no extrapolation into unobserved walls.
        system=w+diags(.06+2.5*(1-ext))+2.6*stiffness+4.2*(stiffness.T@stiffness)
        signed=4.*np.tanh(((q-p)*n).sum(1)/4.)
        h=self.diffuse(spsolve(system.tocsc(),trust*signed),6)*ext
        return h,dict(source=about,pose=pose,effective_points=int(observed.sum()),
                      matching_faces=len(np.unique(ids[observed])),
                      median_projection_mm=float(np.median(d[observed])),
                      field_peak_mm=float(abs(h).max()))

    def train(self,sources):
        ids,fields,info=[],[],{}
        for name,source in sorted(sources.items()):
            try:
                h,meta=self.correspondence(source)
            except ValueError as e:
                info[name]=dict(rejected=str(e))
                continue
            require(not any(np.allclose(h,prior) for prior in fields),"Duplicate donor")
            ids.append(name)
            fields.append(h)
            info[name]=meta
            print(self.key,name,meta["matching_faces"],round(meta["median_projection_mm"],3),flush=True)
        require(len(fields)>=4,"Insufficient independent donors")
        select=self.exterior>.1
        scale=np.sqrt(np.maximum(.005,self.areas[select]))
        scale/=np.sqrt((scale**2).mean())
        X=np.array(fields)[:,select]*scale
        mu,modes,report=fit_pca(X)
        held=leave_one_out(X)
        report.update(ids=ids,leave_one_out_mm=dict(zip(ids,held)),
                      loo_mean_mm=np.mean(held,axis=0).tolist(),donors=info,region=int(select.sum()),
                      chart_sha256=self.chart_sha256,base_sha256=sha256(self.original).hexdigest())
        h=np.zeros((len(self.p),len(modes)+1))
        h[select]=np.vstack([mu,modes]).T/scale[:,None]
        h=self.diffuse(h,5)*self.exterior[:,None]
        # Keep the already calibrated profile and the cavity sill weakly coupled.
        h*= (.12+.88*smooth(1.,6.,abs(self.p[:,0])))[:,None]
        fields=h.T[:,:,None]*self.norm
        return fields,report

    def load_population(self):
        path=self.root/"basis"/self.key
        report=read_json(path.with_suffix(".json"))
        require(report["chart_sha256"]==self.chart_sha256 and
                report["base_sha256"]==sha256(self.original).hexdigest() and
                report["basis_sha256"]==digest(path.with_suffix(".npz")),"Stale population")
        with np.load(path.with_suffix(".npz"),allow_pickle=False) as data:
            fields=data["fields"]
        require(fields.shape==(report["kept"]+1,len(self.p),3) and np.isfinite(fields).all(),
                "Invalid population fields")
        return fields


def train(root):
    from nose_donors import load_donors
    sources=load_donors(root.parent/"nose-donors")
    sources["artec"]=orient(*read_scan(root.parent/"nose-scans"/"face-ply.zip"))
    folder=root/"basis"
    folder.mkdir(exist_ok=False)
    for key in CENTRES:
        chart=Chart(root,key)
        fields,info=chart.train(sources)
        dest=folder/(key+".npz")
        np.savez_compressed(dest,fields=fields.astype("<f4"))
        info.update(basis_sha256=digest(dest),bytes=dest.stat().st_size)
        write_json(dest.with_suffix(".json"),info)
        print(key,"variance",info["retained"],"LOO",info["loo_mean_mm"],flush=True)


if __name__=="__main__":
    parser=ArgumentParser(description=__doc__)
    parser.add_argument("root",type=Path)
    train(parser.parse_args().root.resolve())

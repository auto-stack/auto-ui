"""Transfer V6's paired scan field to an HM08 recipient in nominal millimetres.

The frozen correspondence uses only the training mean and the recipient's
neutral landmarks. No scan other than the training field is read by dense().
"""
from argparse import ArgumentParser
from pathlib import Path

import numpy as np
from scipy.interpolate import RBFInterpolator
from scipy.sparse import coo_matrix
from scipy.spatial import cKDTree

from bake import write_json
from face_v6_stats import DRIVERS, LM, OBS, REGIONS, predict, rigid
from mv_measure import digest, read_json
from nose_scan import project
from nose_topology import mirror
from nose_v5_holdout import barycentric
from surface import normalize, smooth
from verify import require

# Registered HM08 control rows, before UV splits. Bilateral labels are in
# model coordinates. These are engineering correspondences, not diagnoses.
AXIS=dict(tip=297,subnasale=5342,philtrum=455,upper_lip=467,lip_seam=468,lower_lip=495)
SIDE=dict(alar_base=11749,alar_outer=7057,mouth_corner=7195,
          inner_eye=11697,outer_eye=6915,cupid=7220,cheek=11936,fold=7134)
BAND=np.array([2.25,3.10,1.78,2.13,3.60])
REST=np.array([.22,.58,.17,.19,.72])
SMILE=np.array([.42,.68,.32,.38,.96])


def load_field(lab):
    lab=Path(lab)
    evidence=read_json(lab/"statistical.json")
    stamp=digest(lab/"field.npz")
    require(stamp==evidence["basis_sha256"]==read_json(lab/"population.json")["sha256"],
            "Changed scan field")
    spec=evidence["protocol"]
    from face_v6_donors import GROUPS
    require(all(tuple(spec[k])==GROUPS[k] for k in ("train","test")) and
            not set(spec["train"])&set(spec["test"]) and
            tuple(spec["drivers"])==DRIVERS and tuple(spec["regions"])==REGIONS,
            "Changed V6 split or landmarks")
    with np.load(lab/"field.npz",allow_pickle=False) as npz:
        f=dict(npz)
    ids=f["region"]>=0
    require(ids.sum()==805 and not ids[OBS].any() and not f["stable"][ids].any()
            and np.all(f["weights"][ids]>0.),"Invalid transfer region")
    return f,stamp


def anchors(model):
    names=AXIS.copy()
    m=mirror()
    for k,i in SIDE.items():
        names[k+"_neg"],names[k+"_pos"]=m[i],i
    require(set(names)==set(LM),"Incomplete landmark chart")
    idx=model.ids[[names[k] for k in LM]]
    require(model.head[idx].all() and len(set(idx))==len(idx),"Unregistered landmarks")
    return idx


def protect(model):
    """Broad skin support, with a hard hold at the naris and lip contact."""
    a,y,z=model.a,model.y,model.z
    top=smooth(7.,1.,y)
    seam=smooth(model.seam+2.75,model.seam+6.3,y)
    # Use a compact supported union. The central airway, nasal rim and the
    # two banks of lip contact must be motionless under this layer alone.
    central=smooth(12.8,6.,a)*smooth(model.sn-1.2,model.sn-4.0,y)*smooth(-3.,.0,z)
    lateral=smooth(model.root[0]-.8,model.root[0]+3.,a)*smooth(-28.,-16.,z)
    return model.active*top*seam*np.maximum(central,lateral)


def kernel(source,target,regions,mass):
    """Sparse area-aware Wendland interpolation, including soft fade."""
    width=BAND[regions]
    pairs=cKDTree(target).sparse_distance_matrix(cKDTree(source),3.*width.max(),output_type="coo_matrix")
    i,j=pairs.row,pairs.col
    t=pairs.data/(3.*width[j])
    w=mass[j]*(1.-np.minimum(t,1.))**4*(1.+4.*t)/(width[j]**2)
    sums=np.bincount(i,weights=w,minlength=len(target))
    w/=np.maximum(sums[i],1.e-12)
    a=coo_matrix((w,(i,j)),shape=(len(target),len(source))).tocsr()
    a.eliminate_zeros()
    return a,smooth(.025,.78,sums)


def bounded(v,cap):
    """Smooth norm limiter with a finite derivative at zero."""
    return v*(cap/np.sqrt(cap**2+np.sum(v*v,axis=1)))[:,None]


class Transfer:
    def __init__(self,m,field):
        self.m=m
        self.field=field
        template=field["template"]
        idx=anchors(m)
        self.driven=idx[[list(LM).index(k) for k in DRIVERS]]
        self.R,self.t=rigid(m.p[self.driven],template[OBS])
        # Landmark warp is needed only to find addresses on the recipient.
        # Do not warp the predicted residuals or they collapse to the V6 face.
        keep=field["region"]>=0
        self.reg=field["region"][keep]
        self.mass=field["weights"][keep]
        knots=template[list(LM.values())]
        warp=RBFInterpolator(knots,m.p[idx],kernel="thin_plate_spline",smoothing=1.5)
        seed=warp(template[keep])
        outer=m.head&(m.a<53.)&(m.y<8.)&(m.y>m.seam-2.)&(m.z>-33.)
        faces=m.f[outer[m.f].all(1)]
        a,b,c=m.p[faces].transpose(1,0,2)
        faces=faces[normalize(np.cross(b-a,c-a))[:,2]>.08]
        self.q,self.n,face=project(m.p,faces,seed)
        tri=faces[face]
        weights=barycentric(m.p[tri],self.q)
        require(weights.min()>-1.e-5 and np.allclose(weights.sum(1),1.),"Invalid recipient projection")
        self.backward=coo_matrix((weights.ravel(),(np.repeat(np.arange(len(seed)),3),tri.ravel())),
                                 shape=(len(seed),len(m.p))).tocsr()
        require(np.allclose(self.backward@m.p,self.q,atol=1.e-5),"Projection drift")
        mask=protect(m)
        rows=np.union1d(np.flatnonzero(mask>0),tri.ravel())
        self.rows=rows
        self.forward,fade=kernel(self.q,m.p[rows],self.reg,self.mass)
        self.weight=mask[rows]*fade
        self.distance=np.linalg.norm(seed-self.q,axis=1)
        require(np.percentile(self.distance,95)<5. and np.isfinite(self.distance).all(),
                "Landmark warp failed")
        self.support=np.asarray(self.forward.T@self.weight).ravel()>1.e-8
        require(all(self.support[self.reg==i].any() for i in range(5)),"Missing region")

    def predict(self):
        m=self.m
        def solve(name,x):
            model=[self.field[name+"_"+s] for s in ("m","s","mu","coef")]
            return predict(model,x.ravel()).reshape(-1,3)
        rest=solve("neutral",m.p[self.driven]@self.R+self.t)
        expr=solve("expression",m.moves[1][self.driven]@self.R)
        return (rest-self.t)@self.R.T,expr@self.R.T

    def apply(self):
        rest,motion=self.predict()
        # Admit mostly normal relief and preserve tangential registration.
        residual=rest-self.q
        normal=np.sum(residual*self.n,axis=1)[:,None]*self.n
        orig=self.backward@self.m.moves[1]
        signal=np.hstack([bounded(.48*normal+.095*(residual-normal),REST[self.reg]),
                          bounded(.39*(motion-orig),SMILE[self.reg])])
        out=np.zeros((len(self.m.p),6))
        out[self.rows]=(self.forward@signal)*self.weight[:,None]
        require(np.isfinite(out).all() and not np.any(out[~self.m.head]),"Unsafe scan output")
        evidence=self.summary(rest,motion,orig,out)
        return out[:,:3].copy(),out[:,3:].copy(),evidence

    def summary(self,rest,motion,orig,out):
        back=self.backward@out
        stats={}
        for i,name in enumerate((*REGIONS,"all")):
            sel=self.reg==i if name!="all" else self.reg>=0
            def rms(x):
                return float(np.sqrt(np.average((x[sel]**2).sum(1),weights=self.mass[sel])))
            stats[name]=dict(samples=int(sel.sum()),supported=int(self.support[sel].sum()),
                projection_p95_mm=float(np.percentile(self.distance[sel],95)),
                transferred_rest_rms_mm=rms(back[:,:3]),transferred_expression_rms_mm=rms(back[:,3:]),
                neutral_target_rms_mm=[rms(rest-self.q),rms(rest-self.q-back[:,:3])],
                expression_target_rms_mm=[rms(motion-orig),rms(motion-orig-back[:,3:])])
        lengths=np.linalg.norm(out.reshape(-1,2,3),axis=-1)
        return dict(regions=stats,rows=int((lengths.max(1)>1.e-6).sum()),
                    peak_mm=lengths.max(0).tolist(),landmarks=len(LM),drivers=len(DRIVERS),
                    metric="unit transfer gain, BEFORE fusion. Targets are predictions, not observed surface errors.")


def dense(model,lab):
    """V6 recipient -> rest offset, added expression displacement, JSON metrics."""
    field,stamp=load_field(lab)
    rest,smile,summary=Transfer(model,field).apply()
    summary["basis_sha256"]=stamp
    return rest,smile,summary


def relay(transfer,field):
    """Round trip a vector field. Skip the artistic attenuation for this test."""
    matrix=transfer.backward[:,transfer.rows]@transfer.forward
    require(np.allclose(matrix@np.ones(len(transfer.reg)),1.,rtol=0,atol=1.e-7),
            "Unsupported correspondence")
    return (matrix@field.transpose(1,0,2).reshape(len(transfer.reg),-1)).reshape(
            len(transfer.reg),len(field),3).transpose(1,0,2)


def validate(transfer,encoded):
    """Compare held-out changes on their known source addresses after resampling.

    The chart and interpolator are frozen per V6 head. This isolates vector
    transport and prediction losses from the deliberate limits on actual
    V7 displacements, regularization and differences between identities.
    """
    f=transfer.field
    active=f["region"]>=0
    result={}
    for j,name in enumerate(("neutral","expression")):
        model=[f[name+"_"+s] for s in ("m","s","mu","coef")]
        target=encoded[:,j,active,:]
        generated=np.asarray([predict(model,p[OBS].ravel()) for p in encoded[:,j]]).reshape(target.shape)
        base=model[2].reshape(target.shape[1:])
        # Keep absolute motion on AU12. Use shifts from the mean for rest,
        # avoiding interpolation of the recipient's absolute 3D translation.
        offset=base if not j else 0.
        relayed=relay(transfer,target-offset)+offset
        prediction=relay(transfer,generated-offset)+offset
        baseline=relay(transfer,np.broadcast_to(base,target.shape)-offset)+offset
        scores={}
        for i,key in enumerate((*REGIONS,"all")):
            sel=transfer.reg==i if key!="all" else transfer.reg>=0
            def rms(test):
                d2=np.sum((test[:,sel]-target[:,sel])**2,axis=2)
                return np.sqrt(np.average(d2,axis=1,weights=transfer.mass[sel]))
            raw,actual,loss=rms(baseline),rms(prediction),rms(relayed)
            scores[key]=dict(samples=int(sel.sum()),mean_rms_mm=float(raw.mean()),
                             predicted_rms_mm=float(actual.mean()),improved=int((actual<raw).sum()),
                             transfer_only_rms_mm=float(loss.mean()),transfer_only_max_case_rms_mm=float(loss.max()))
        result[name]=scores
    return result


def audit(root,lab):
    from face_v6_donors import load_pairs,GROUPS
    from face_v6_model import Midface
    from face_v6_stats import encode
    from face_v6_views import pair,KEYS
    # Freeze both correspondence charts before opening the eight test pairs.
    f,stamp=load_field(lab)
    heads={}
    for key in KEYS:
        actor,folder=pair(root,key,True)
        recipe=read_json(root/("controls" if key==actor else "studies")/(key+".at"))
        path=folder/(key+".glb")
        require(digest(path)==recipe["glb_sha256"],"V6 reference drift")
        heads[key]=Transfer(Midface(path,actor,recipe["driver"]),f)
    data=load_pairs(lab.parent/"face-v6-donors","test")
    require(tuple(data)==GROUPS["test"],"Changed test group")
    encoded=encode(data,f["template"],f["stable"])
    results={}
    for key,chart in heads.items():
        summary=chart.apply()[2]
        check=validate(chart,encoded)
        results[key]=dict(chart=summary,heldout=check)
    return dict(version=7,train=len(GROUPS["train"]),test=len(data),basis_sha256=stamp,
                code_sha256=digest(__file__),cases=results,
                metric="Area-weighted RMS averaged per identity, nominal model mm. "
                "805 vectors transported to V6 and back without gain or clipping. "
                "This tests resampling, not the physical scan error of a final character.")


if __name__=="__main__":
    cli=ArgumentParser(description=__doc__)
    cli.add_argument("root",type=Path,help="V6 review folder")
    cli.add_argument("lab",type=Path,help="V6 lab with trained field")
    cli.add_argument("output",type=Path)
    cli.add_argument("--write",action="store_true")
    args=cli.parse_args()
    evidence=audit(args.root.resolve(),args.lab.resolve())
    if args.write:
        args.output.parent.mkdir(exist_ok=True,parents=True)
        write_json(args.output,evidence)
    else:
        require(read_json(args.output)==evidence,"Changed dense relay")
    for key,r in evidence["cases"].items():
        print(key,{n:c["all"] for n,c in r["heldout"].items()})

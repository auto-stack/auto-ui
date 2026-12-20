"""Cross-subject motion prior, spatial residual and local contact constraints.

All inputs are expressed in head-local nominal millimetres. Test positions never
enter the predictor. Only the observed displacements enter the right hand side.
"""
from functools import lru_cache
from pathlib import Path
import numpy as np
from scipy.sparse import csr_matrix, diags
from scipy.sparse.linalg import splu
from scipy.spatial import cKDTree
from scipy.linalg import solve as linear

from face_v6_model import surface_component
from face_v159_basis import derivatives
from face_v159_transfer import register
from face_v1510_base import read
from face_v1510_source import entry
from face_v1510_tissue_repair import tongue_indices,inbetweens
from mv_measure import read_json
from surface import smooth
from verify import require

SPEC=Path(__file__).with_suffix('.at')
CFG=read_json(SPEC)
PEERS={'speech_a':'speech_b','speech_b':'speech_a','gaze_a':'gaze_b','gaze_b':'gaze_a'}

def biharmonic(base, f, ids, res):
    """Minimize the squared normalized Laplacian with soft control pins."""
    edges = np.vstack([f[:, [i, (i + 1) % 3]] for i in range(3)])
    edges = np.unique(np.sort(edges, axis=1), axis=0)
    lengths = np.linalg.norm(base[edges[:, 1]] - base[edges[:, 0]], axis=1)
    weights = 1. / np.maximum(lengths, .8)
    adjacency = csr_matrix((weights, edges.T), shape=(len(base), len(base)))
    adjacency = adjacency + adjacency.T
    degree = np.asarray(adjacency.sum(1)).ravel()
    require(np.all(degree > 0.), 'Isolated vertices in motion mesh')
    lap = diags(1. / degree) @ adjacency - diags(np.ones(len(base)))
    strength = np.full(len(base), .00005)
    strength[ids] = 16.
    rhs = np.zeros((len(base), len(res) * 3))
    rhs[ids] = 16 * res.transpose(1, 0, 2).reshape(len(ids), -1)
    lu = splu((lap.T @ lap + diags(strength)).tocsc())
    inc = np.column_stack([lu.solve(x) for x in rhs.T])
    return inc.reshape(len(base), len(res), 3).transpose(1, 0, 2)


def infer(neutral,tri,ids,observed,donors,cfg=CFG):
    """Predict an entire surface using other identities' motion and sparse samples."""
    ids=np.asarray(ids)
    require(ids.ndim==1 and np.issubdtype(ids.dtype,np.integer) and
            np.all((ids>=0)&(ids<len(neutral))),'Control outside motion mesh')
    require(observed.shape==(len(observed),len(ids),3) and len(set(ids))==len(ids)>10
            and np.isfinite(observed).all() and np.isfinite(neutral).all(),'Invalid motion input')
    if not donors:
        return biharmonic(neutral,tri,ids,observed)
    library=np.concatenate(donors,axis=0)
    require(library.shape[1:]==neutral.shape and np.isfinite(library).all(),'Invalid donor')
    x=library[:,ids].reshape(len(library),-1)
    y=observed.reshape(len(observed),-1)
    coeff=linear(x@x.T+np.eye(len(x))*cfg['ridge'],x@y.T,assume_a='pos').T
    prior=np.einsum('st,tij->sij',coeff,library)
    return prior+biharmonic(neutral,tri,ids,observed-prior[:,ids])


@lru_cache(maxsize=5)
def load_peer(key):
    _,f,_,data=read(key,False)
    return f,data['aligned']-data['base']


def estimate(key,k,d,f,cfg=CFG):
    R,idx,w,valid=register(k,d['base'])
    ids=d['ids'][valid[d['ids']]]
    require(not d['masks']['face'][ids].any(),'Spatial leakage')
    donors=[]
    if key in PEERS:
        peer=PEERS[key]
        require(entry(peer)['subject']!=entry(key)['subject'] and
                entry(peer)['action']==entry(key)['action'],'Wrong cross-person protocol')
        tri,delta=load_peer(peer)
        require(np.array_equal(f,tri),'Different correspondence')
        donors.append(delta)
    anchors=d['aligned'][:,ids]-d['base'][ids]
    prediction=infer(d['base'],f,ids,anchors,donors,cfg)@R
    return prediction,idx,w,valid,ids


def temporal(shapes,reference,times,penalty):
    # Preserve observed accelerations. Penalize curvature in the correction
    # relative to the same-action reconstruction, never between first and last.
    _,d2=derivatives(times)
    a=np.eye(len(times))+penalty*d2.T@d2
    return reference+np.linalg.solve(a,(shapes-reference).reshape(len(times),-1)).reshape(shapes.shape)


def transfer(p,reference,estimated,idx,w,valid,skin,cfg=CFG):
    """Spatially extend the residual using the neutral registration only."""
    sites=np.einsum('ij,ijc->ic',w,p[idx])
    prior=np.stack([np.einsum('ij,ijc->ic',w,(q-p)[idx]) for q in reference])
    pts=sites[valid]
    shifts=estimated[:,valid]-prior[:,valid]
    result=reference.copy()
    tree=cKDTree(pts)
    selected=np.flatnonzero(skin&(abs(p[:,0])<78.)&(abs(p[:,1])<100.)&(p[:,2]>-80.))
    radius=cfg['radius_mm']
    for start in range(0,len(selected),2048):
        ix=selected[start:start+2048]
        dist,keys=tree.query(p[ix],k=128)
        kernel=np.exp(-.5*(dist/radius)**2)
        kernel*=smooth(3.3*radius,1.3*radius,dist[:,0,None])/(.02+kernel.sum(1,keepdims=True))
        for q,v in zip(result,shifts,strict=True):
            delta=np.einsum('ij,ijc->ic',kernel,v[keys])
            q[ix]+=delta*np.minimum(1.,cfg['max_delta_mm']/np.maximum(1.e-8,np.linalg.norm(delta,axis=1)))[:,None]
    return result


def support(driver,cfg=CFG):
    p=driver.p
    skin=surface_component(p,driver.f,520)[0]
    x,y,z=p.T
    a=abs(x)
    h=y-p[520,1]
    def feather(x,y,limits):
        a,b,c,d=limits
        require(0<a<b and 0<c<d,'Invalid fade edges')
        return smooth(b,a,x)*smooth(d,c,y)
    lip=feather(a,abs(h),cfg['lips'])*smooth(-45.,-25.,z)
    eye=np.zeros_like(x)
    for socket in driver.eyes:
        eye=np.maximum(eye,feather(abs(x-socket.c[0]),abs(y-socket.c[1]),cfg['orbit'])*smooth(-70.,-40.,z))
    return skin,np.where(skin,np.maximum(lip,eye),1.)


def compose(driver,base,visual,anatomy,times,cfg=CFG):
    # A wider jaw excursion requires a longer transition on the philtrum.
    # Size it once per clip to avoid changing the boundary from frame to frame.
    gap=float(np.max(visual[:,468,1]-visual[:,493,1]))
    scale=1.+dict(f1=0.,m1=.32)[driver.k]*smooth(10.8,13.3,gap)
    x0,x1,y0,y1=cfg['lips']
    skin,mask=support(driver,dict(cfg,lips=[x0,x1,y0*scale,y1*scale]))
    # The inner rim and rigid inserts retain the contact solution; the
    # transition band uses a temporally regularized residual in the same chart.
    work=np.flatnonzero(skin&(mask>0.))
    # Rebase the aperture on the local soft-tissue translation. Carry the
    # tongue and the two arches under precisely the same shift.
    p=driver.p
    local=(abs(p[:,0])<26)&(abs(p[:,1]-p[520,1])<11.)&(p[:,2]>-33.)&skin
    shift=np.mean(anatomy[:,local]-visual[:,local],1)
    shift=temporal(shift,np.zeros_like(shift),times,.10)
    adjust=skin&(p[:,1]<0.)
    adjust[driver.teeth]=True
    adjust[tongue_indices(driver)]=True
    visual=visual.copy()
    visual[:,adjust]+=shift[:,None]
    result=anatomy.copy()
    result[:,~skin]=visual[:,~skin]
    w=mask[work,None]
    grad=temporal(visual[:,work],anatomy[:,work],times,cfg['time_penalty'])
    core=smooth(.35,.94,w)
    result[:,work]+=w*((grad-anatomy[:,work])+core*(visual[:,work]-grad))
    return result


def clearance(driver,positions):
    """Search a small constant translation, preserving whole-clip arch accelerations."""
    from face_v1511_dental import calibrate
    out,stats=calibrate(driver,positions)
    teeth=inbetweens(out[:,driver.teeth])
    trees=[cKDTree(row) for row in inbetweens(out[:,driver.region])]
    def gap(delta):
        return float(min(tree.query(row+delta,distance_upper_bound=1.5)[0].min(initial=1.5)
                         for row,tree in zip(teeth,trees)))
    start=gap(0.)
    delta=np.zeros(3)
    if start<1.0:
        choices=sorted(([0.,v,z] for v in np.arange(0.,2.6,.5) for z in np.arange(0.,-3.1,-.5)),
                       key=lambda q:np.dot(q,q))
        for delta in choices:
            if gap(delta)>1.12:break
        else:raise ValueError('No feasible arch clearance')
        out[:,np.r_[driver.teeth,tongue_indices(driver)]]+=delta
    return out,dict(stats,offset_mm=list(delta),nearest_before_mm=start,nearest_after_mm=gap(delta))


def widen(driver,visual,prior,metadata,d,cams,key,cfg=CFG):
    """Re-solve saturated apertures with the independently tested jaw excursion."""
    from face_v1510_solve import drive,train,measurements,system,design
    from face_v1510_vision import SENSE
    from face_v1510_tissue_repair import repair
    poses=np.array(metadata['driver']['params'])
    limit=cfg['max_open_mm'][driver.k]
    require(11.<=limit<=14.,'Outside verified dental range')
    if poses[:,0].max()>=10.999 and limit>11.:
        train_data,keep=train(d,read_json(SENSE/(key+'.json')),cams)
        obs=measurements(driver.k,d,train_data)
        base,lo,hi=design([driver.measure(q) for q in prior],driver)
        hi[:,0]=24.
        unconstrained=system(base,obs,keep,d['times'],lo,hi)
        # Smoothly approach the anatomical limit rather than flattening the
        # high-amplitude part of the performance at one constant aperture.
        extra=np.maximum(0.,unconstrained[:,0]-11.)
        expanded=11.+(limit-11.)*np.tanh(extra/(limit-11.))
        poses[:,0]=np.where(extra>0.,np.maximum(poses[:,0],expanded),poses[:,0])
        visual=np.stack([drive(driver,q,x)[0] for q,x in zip(prior,poses,strict=True)])
        visual,_=repair(driver,visual)
    return visual,poses

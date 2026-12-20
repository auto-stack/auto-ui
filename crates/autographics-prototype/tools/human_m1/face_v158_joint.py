"""Fit a smooth lower-face warp jointly to 3D identity, 2D silhouettes and the animated rig."""
from hashlib import sha256
from pathlib import Path
import numpy as np
from scipy.optimize import lsq_linear

from bake import WORK
from face_v6_finish import area_vector
from face_v6_model import rotate,surface_component
from face_v8_calibration import raster
from face_v8_topology import geometric
from face_v10_motion import marks
from face_v12_projection import mesh,edges,reference,matrix,rig,project,line_residual
from face_v155_base import warp_depth
from face_v157_jaw import surface,registration
from nose_v5_mesh import parse,channel,repack
from mv_measure import digest,read_json
from surface import normalize,smooth
from verify import require

ROOT=WORK/'face-v15-8-lab'
OLD=WORK/'face-v15-7-lab'
PLAN=read_json(Path(__file__).with_name('face_v158.at'))
ACTORS=('f1','m1')
LIMITS={'shape':(0.,2.),'contour':(0.,2.),'motion':(0.,1.),'ridge':(.02,1.)}
BOUND=np.array([1.65,1.25,.55,1.65,1.7,1.5,1.5,1.2,1.7,1.8,1.35,1.4])


def check(cfg):
    require(isinstance(cfg,dict) and set(cfg)==set(LIMITS) and
            all(type(cfg[n]) in (float,int) and lo<=cfg[n]<=hi for n,(lo,hi) in LIMITS.items())
            and cfg['shape']+cfg['contour']>0,'Invalid joint fit')


def modes(p):
    x,y,z=p.T
    u=abs(x)
    s=np.tanh(x/15.)
    support=smooth(-9.,-24.,y)*smooth(-94.,-72.,y)*smooth(66.,51.,u)*smooth(-79.,-48.,z)
    def g(cx,cy,w,h):
        return support*np.exp(-((u-cx)/w)**2-((y-cy)/h)**2)
    result=np.zeros((len(p),3,len(BOUND)))
    result[:,2,:6]=np.stack([g(0,-54,13,13),g(0,-67,18,12),g(1,-34,13,10),
        g(18,-45,10,14),g(31,-48,14,14),g(34,-29,14,12)],axis=1)
    result[:,0,6:10]=np.stack([s*g(19,-61,14,14),s*g(39,-47,17,13),
                               s*g(49,-30,14,19),s*g(30,-29,13,13)],axis=1)
    result[:,1,10:]=np.stack([g(0,-69,16,13),g(31,-53,17,12)],axis=1)
    # Keep the lip seam and the oral inserts coupled. The expression
    # layer handles vermilion motion after the joint solve.
    oral=smooth(34.,22.,u)*smooth(-44.,-34.,y)
    result*=1.-.95*oral[:,None,None]
    return result


def apply(p,coeff):
    active=(p[:,1]<-9.)&(p[:,1]>-94.)&(abs(p[:,0])<66.)&(p[:,2]>-79.)
    result=np.zeros_like(p)
    result[active]=np.einsum('ijk,k->ij',modes(p[active]),coeff)
    return result


def samples(k,p,f):
    # Reject background hits where either surface is near an open boundary.
    xyz,tri,_=surface(k)
    chart=raster(p,f,68)
    uv=registration(k,chart[:,:,:2].reshape(-1,2),xyz)
    ref=warp_depth(raster(2.*xyz,tri,160)[:,:,2]/2.,uv).reshape(chart.shape[:2])
    x,y,z=chart.transpose(2,0,1)
    valid=np.isfinite(ref)&(abs(ref-z)<10.)&(z> -54.)
    dzdy,dzdx=np.gradient(z)
    valid&=np.isfinite(dzdy+dzdx)&(abs(dzdy)<1.4)&(abs(dzdx)<1.6)
    masks={'chin':(abs(x)<15)&(y>=-60)&(y< -44),
           'jaw':(abs(x)>=15)&(abs(x)<=40)&(y>=-55)&(y< -29),
           'mouth':(abs(x)<26)&(y>=-38)&(y< -19)}
    for n,mask in masks.items():
        take=valid&mask
        require(take.sum()>.65*mask.sum(),'Insufficient identity samples '+n)
        # Predicted surface depth at the same ray includes tangential motion.
        slope=np.stack([-dzdx[take],-dzdy[take],np.ones(take.sum())],axis=1)
        jac=np.einsum('ij,ijk->ik',slope,modes(chart[take]))
        yield n,jac,(ref-z)[take]


def outlines(k,p,center,f):
    # Re-project the active outline for every perturbation. Keep the old
    # scale, camera and translation. Centring the frontal residual removes
    # reference cropping bias without offering an asymmetric warp.
    require(digest(OLD/'contour.json')==PLAN['contour'],'Changed grey target')
    data=read_json(OLD/'contour.json')['actors'][k]
    seg=edges(f[(p[:,1]>-108.)[f].all(1)])
    for tag,item in data['views'].items():
        kind=item['kind']
        ref=reference(WORK,k,kind)
        cam=matrix(k,rig(k,item['angle']))
        frame=item['frame']
        keep=np.isin(ref['region'],['jaw','chin','lips'])
        ref=dict(ref,u=ref['u'][keep],line=ref['line'][keep])
        q=p+center
        xy,depth=project(q,cam)
        ys=frame[1]+frame[2]*ref['u']
        active=seg[(xy[seg,1].min(1)<=ys.max()+5)&(xy[seg,1].max(1)>=ys.min()-5)]
        ids,remap=np.unique(active,return_inverse=True)
        seg2=remap.reshape(-1,2)
        basis=modes(p[ids])
        def residual(points):
            err,_=line_residual(project(points,cam)[0],seg2,frame,ref,kind)
            if kind=='front':
                err=(err[:,1:]-err[:,:1])*.5
            return err.ravel()*.01*frame[2]*1.35e3/cam[2]
        base=residual(q[ids])
        delta=np.stack([(residual(q[ids]+.18*basis[:,:,i])-base)/.18 for i in range(len(BOUND))],axis=1)
        yield kind,delta,-base


def solve(k,p,center,f,skin,moves,cfg):
    check(cfg)
    rows=[]
    def block(a,target,weight):
        weight=(weight/len(target))**.5
        rows.append((weight*a,weight*target))
    for name,a,b in samples(k,p,f):
        block(a,b,cfg['shape']*dict(chin=1.1,mouth=1.,jaw=1.)[name])
    for name,a,b in outlines(k,p,center,f):
        block(a,b,cfg['contour']*dict(front=.75,profile=1.72,oblique=3.7)[name])
    # Jointly bound change to edge gradients and to ALL morph endpoints.
    q=np.flatnonzero(skin&(p[:,1]<-15)&(p[:,1]>-76)&(p[:,2]>-49)&(abs(p[:,0])<60))[::6]
    base=modes(p[q])
    for axis in np.eye(3)*2.:
        a=(modes(p[q]+axis)-base).reshape(-1,len(BOUND))
        block(a,np.zeros(len(a)),.7)
    for move in moves:
        a=(modes(p[q]+move[q])-base).reshape(-1,len(BOUND))
        block(a,np.zeros(len(a)),cfg['motion'])
    a,b=map(np.concatenate,zip(*rows))
    reg=np.diag(1./BOUND)*np.sqrt(cfg['ridge'])
    sol=lsq_linear(np.vstack([a,reg]),np.r_[b,np.zeros(len(BOUND))],bounds=(-BOUND,BOUND))
    require(sol.success and np.isfinite(sol.x).all(),'Joint solve failed')
    return sol.x.round(6)


def bake(blob,k,config=None,coefficients=None):
    require(k in ACTORS and sha256(blob).hexdigest()==PLAN[k]['dense'],'Expected V15.7 dense head')
    cfg=PLAN[k]['joint'] if config is None else config
    check(cfg)
    p,f=mesh(blob,k)
    center=p[marks()['tip']].copy()
    p-=center
    skin,unique,weld=surface_component(p,f,520)
    doc,buf=parse(blob)
    actor=doc['meshes'][0]
    pr=actor['primitives'][0]
    attr=pr['attributes']
    def read(i):
        return channel(doc,buf,i).astype(float)
    moves=[read(t['POSITION'])*1000. for t in pr['targets']]
    coeff=solve(k,p,center,f,skin,moves,cfg) if coefficients is None else np.asarray(coefficients)
    require(coeff.shape==BOUND.shape and coeff.dtype.kind in 'if' and
            (abs(coeff)<=BOUND).all(),'Invalid transfer weights')
    def warp(q):
        out=apply(q,coeff)
        out[~skin]=0.
        return out
    offset=warp(p)
    origin=read(attr['POSITION'])
    positions=(origin+offset*.001).astype('<f4')
    actual=(positions-origin)*1000.
    rows=[]
    def shade(q,change,original,tag):
        mask=(change!=0.).any(1)
        mask[f[mask[f].any(1)].ravel()]=True
        mask=np.isin(weld,weld[mask])
        require(not mask[~skin].any(),'Moved an insert')
        if not mask.any():
            return original.copy()
        tris=f[mask[f].any(1)]
        a,b=(area_vector(t,tris) for t in (q,q+change))
        scale=np.linalg.norm(b,axis=1)/np.linalg.norm(a,axis=1)
        rows.append(dict(name=tag,flips=int(((a*b).sum(1)<=0).sum()),lo=float(scale.min()),hi=float(scale.max())))
        require(not rows[-1]['flips'] and scale.min()>.52 and scale.max()<1.60,'Unstable shape '+str(rows[-1]))
        n0,n1=(geometric(t,f,weld,unique) for t in (q,q+change))
        out=original.copy()
        out[mask]=rotate(n0[mask],n1[mask],normalize(original[mask]))
        return out
    normal=read(attr['NORMAL'])
    rest=shade(p,actual,normal,'neutral').astype('<f4')
    patch={attr['POSITION']:positions,attr['NORMAL']:rest}
    for name,t in zip(actor['extras']['targetNames'],pr['targets']):
        delta,dn=read(t['POSITION']),read(t['NORMAL'])
        end=p+delta*1000.
        # Transport the same physical point through the map, including the
        # interior lip surface. This also keeps zero targets exactly zero.
        corr=warp(end)-offset
        moved=(delta+corr*.001).astype('<f4')
        change=actual+(moved-delta)*1000.
        new=shade(end,change,normal+dn,name)
        result=(new-rest).astype('<f4')
        result[(dn==0.).all(1)&(delta==0.).all(1)]=0.
        patch[t['POSITION']]=moved
        patch[t['NORMAL']]=result
    require(all(np.isfinite(arr).all() for arr in patch.values()) and len(pr['targets'])==13,'Malformed jaw')
    doc['asset']['copyright']+=' AGE V15.8 joint facial warp.'
    length=np.linalg.norm(actual,axis=1)
    return repack(doc,buf,patch),dict(controls=cfg,areas=rows,coefficients=coeff.tolist(),
        max_mm=float(length.max()),moved=int((length>.01).sum()),axis_mm=abs(actual).max(0).tolist())

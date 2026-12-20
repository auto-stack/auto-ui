"""Bounded, bilateral cheek/jaw controls. No raster-derived landmarks or fitted per-version camera."""
import numpy as np
from scipy.optimize import lsq_linear
from scipy.ndimage import map_coordinates

from face_v6_model import surface_component,rotate
from face_v8_topology import geometric
from face_v12_projection import (ROWS,edges,frame,matrix,project,rig,kind_for,
                                line_residual,reference,yaw_calibration,mesh)
from face_v12_real import prior
from nose_v5_mesh import parse,channel,repack
from nose_views import CENTRES
from surface import smooth,normalize
from verify import require

CONTROLS=('temple','zygoma','cheek_width','mandible','masseter','malar_depth','cheek_depth','jaw_depth')
BOUNDS=np.array([1.6,2.65,2.50,3.3,1.65,2.2,2.4,1.65])


def basis(p,skin):
    x,y,z=p.T
    u=np.abs(x)
    g=lambda t,w:np.exp(-(t/w)**2)
    # Protect the moving lid complex and mouth inserts, and the scalp
    # and mandibular neck seam. The continuous map crosses UV seams.
    face=skin*smooth(-110.,-62.,z)*smooth(-83.,-56.,y)*smooth(64.,44.,y)
    face*=smooth(18.,35.,u)
    face*=1.-smooth(20.,7.,abs(y-36.))*smooth(56.,44.,u)
    face*=1.-smooth(29.,14.,abs(y-p[520,1]))*smooth(37.,26.,u)
    external=face*smooth(84.,67.,u)*np.sign(x)
    lateral=face*smooth(-51.,-23.,z)
    fields=np.zeros((len(p),3,len(CONTROLS)))
    fields[:,0,0]=external*g(y-37.,17.)*g(u-57.,16.)
    fields[:,0,1]=external*g(y-9.,22.)*g(u-54.,19.)
    fields[:,0,2]=external*g(y+20.,23.)*g(u-45.,19.)
    fields[:,0,3]=external*g(y+40.,21.)*g(u-55.,21.)
    fields[:,0,4]=external*g(y+10.,32.)*g(u-63.,17.)*g(z+68.,25.)
    fields[:,2,5]=lateral*g(y-10.,25.)*g(u-41.,19.)
    fields[:,2,6]=lateral*g(y+17.,19.)*g(u-41.,16.)
    fields[:,2,7]=lateral*g(y+42.,18.)*g(u-37.,23.)
    return fields


def delta(fields,coeff):
    require(np.shape(coeff)==BOUNDS.shape and np.all(np.abs(coeff)<=BOUNDS+.00001),'Unsafe facial range')
    d=np.einsum('ijk,k->ij',fields,coeff)
    return d/np.sqrt(1.+(d*d).sum(1)[:,None]/5.2**2)


def shape_prior(p,n,fields):
    """Training-only soft support. Approximate a ray's depth motion using its normal."""
    d=prior()
    q=p-p[ROWS['tip']]
    x,y,z=q.T
    valid=(abs(x)>24)&(abs(x)<51)&(y>-43)&(y<23)&(n[:,2]>.55)&(z>-49)
    ids=np.flatnonzero(valid)
    uv=np.stack([y[ids]+80,x[ids]+80])
    low,mu,high=[map_coordinates(d[key],uv,order=1,cval=np.nan) for key in ('p10','z','p90')]
    good=np.isfinite(low+mu+high)
    ids=ids[good]
    require(len(ids)>100,'Sparse training prior')
    band=np.clip((high-low)[good]/2.,2.,9.)
    target=np.clip(mu[good]-z[ids],-5.,5.)*.45
    # Avoid bias from nonuniform local tessellation.
    _,sel=np.unique(np.round(q[ids,:2]/3.),axis=0,return_index=True)
    idx=ids[sel]
    a=np.einsum('ijk,ij->ik',fields[idx],n[idx])/n[idx,2:3]
    w=4./band[sel]
    return a*w[:,None],target[sel]*w


def fit(work,k,p,f,n,fields):
    ed=edges(f[(p[:,1]>-106.)[f].all(1)])
    calibration=yaw_calibration(work,k,p,f)
    contexts=[]
    for angle in (0,calibration['yaw'],45):
        view=kind_for(angle)
        params=matrix(k,rig(k,angle))
        ref=reference(work,k,view)
        reg=frame(k,angle,p,ed)
        # Keep only edges crossing the rows of interest. Include a
        # vertical margin well beyond the bounded foreground displacement.
        xy,_=project(p,params)
        y=xy[ed,1]
        keep=(y.max(1)>reg[1]+ref['u'].min()*reg[2]-20)&(y.min(1)<reg[1]+ref['u'].max()*reg[2]+20)
        ids,loc=np.unique(ed[keep],return_inverse=True)
        contexts.append((params,ref,view,reg,loc.reshape(-1,2),p[ids],fields[ids]))
    # Hinge on the aggregate absolute error at the legacy camera, with
    # a 0.05 pp improvement margin. This view is part of the training set.
    def residual(c):
        rows=[]
        for i,(params,ref,view,reg,edge,a,b) in enumerate(contexts):
            xy,_=project(a+delta(b,c),params)
            e,_=line_residual(xy,edge,reg,ref,view)
            if i==2:
                base,_=line_residual(project(a,params)[0],edge,reg,ref,view)
                rows.append([25.*max(0.,abs(e).mean()-abs(base).mean()+.05)])
            else:
                rows.append(e.flatten()*2.25/np.sqrt(e.size))
        return np.concatenate(rows)
    a,b=shape_prior(p,n,fields)
    weight=.72/np.sqrt(len(b))
    start=np.zeros(len(BOUNDS))
    c=start.copy()
    for _ in range(3):
        y=residual(c)
        step=np.where(c+.10>BOUNDS,-.10,.10)
        j=np.stack([(residual(c+row)-y)/s for row,s in zip(np.diag(step),step)],axis=1)
        matrix_stack=np.vstack([j,weight*a,np.diag(.48/BOUNDS)])
        rhs=np.r_[j@c-y,weight*b,start]
        solved=lsq_linear(matrix_stack,rhs,bounds=(-BOUNDS,BOUNDS))
        require(solved.success,'Fit did not converge')
        c=.12*c+.88*solved.x
    return c,dict(yaw=calibration,ray_support=len(b),
                  coefficients=dict(zip(CONTROLS,c.tolist())),before=float(np.linalg.norm(residual(start))),
                  after=float(np.linalg.norm(residual(c))))


def bake(work,k,blob):
    p,f=mesh(blob,k)
    doc,buf=parse(blob)
    pr=doc['meshes'][0]['primitives'][0]
    attrs=pr['attributes']
    skin,unique,weld=surface_component(p,f,520)
    n=channel(doc,buf,attrs['NORMAL']).astype(float)
    fields=basis(p,skin)
    coeff,stats=fit(work,k,p,f,n,fields)
    shift=delta(fields,coeff)
    length=np.linalg.norm(shift,axis=1)
    require(not np.any(shift[~skin]) and stats['after']<stats['before'],'Out-of-region change or poor fit')
    stats.update(max_mm=float(length.max()),rows=int((length>.01).sum()))
    q=p+shift
    def update(x,y,normal):
        return rotate(geometric(x,f,weld,unique),geometric(y,f,weld,unique),normal)
    rest=update(p,q,n)
    origin=np.array(CENTRES[k])*1000.
    out={attrs['POSITION']:((q+origin)*.001).astype('<f4'),attrs['NORMAL']:rest.astype('<f4')}
    for t in pr['targets']:
        movement=channel(doc,buf,t['POSITION']).astype(float)*1000.
        old=normalize(n+channel(doc,buf,t['NORMAL']))
        shade=update(p+movement,q+movement,old)
        out[t['NORMAL']]=(shade-rest).astype('<f4')
    doc['asset']['copyright']+=' AGE V12. Bounded cheek and jaw transfer, new normals.'
    return repack(doc,buf,out),stats

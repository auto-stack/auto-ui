"""Multi-camera visual servo for the frozen V15.9 expression trajectory.

Solve one banded quadratic system for a whole clip, with a local linearization
of tooth visibility at each pose. The third camera never enters this module.
"""
from pathlib import Path
import numpy as np
from scipy.linalg import solve as linear

from face_v8_calibration import raster
from face_v158_paired import project
from face_v159_basis import derivatives
from face_v159_transfer import register
from face_v1510_vision import FRONT,SECOND,TEST
from mv_measure import read_json
from verify import require

CFG=read_json(Path(__file__).with_suffix('.at'))
FIELDS=('lip_mm','width_mm','dental_mm','left_lid_mm','right_lid_mm','yaw_deg','pitch_deg')
PROFILE=np.array([.32,.60,.82,.95,1.,.95,.82,.60,.32])
SIGMA=np.array([1.,2.8,1.,1.1,1.1,5.,5.])


def train(d,obs,cams,cfg=CFG):
    require(cfg['cameras']==[FRONT,SECOND] and cfg['held_camera']==TEST and
            set(cfg['held_frames'])=={2,13} and obs['tags']==d['tags'],'Incorrect split or time')
    mask=~np.isin(np.arange(len(d['tags'])),cfg['held_frames'])
    inputs={}
    for c in cfg['cameras']:
        rows=obs['views'][c]
        require([v['tag'] for v in rows]==d['tags'],'Unsynchronized landmarks')
        inputs[c]=(cams[c],[r if take else None for r,take in zip(rows,mask)])
    return inputs,mask


def jacobian(cam,center,axes):
    # Project a one-millimetre centred segment at actual working depth.
    tip=project(cam,center+axes*.5)[0]
    tail=project(cam,center-axes*.5)[0]
    return (tip-tail).T


def targets(row,cam,axes,world):
    # Work in the moving head axes, +Y upward. Eye apertures are measured
    # independently. A cropped temple must not determine the scale.
    def local(center):
        xy=np.linalg.pinv(jacobian(cam,world(center),axes[:2]))
        return xy
    m=local([0.,-29.,-18.])
    x=np.array(row['lower'])-row['upper']
    profile=np.maximum(0.,-(x@m.T)[1:-1,1])
    width=float((m@np.subtract(*row['outer'][::-1]))[0])
    # Soft enamel area inside the inner lip mask, corrected for foreshortening.
    coverage=float(row['tooth_px']*abs(np.linalg.det(m)))
    eye=[];iris=[]
    for sign,e in zip((-1,1),row['eyes']):
        ctr=[sign*31.,30.,-30.]
        u=local(ctr)
        height=float(-(u@e['gap'])[1])
        # The landmark model leaves a 1-2 mm floor on optically closed lids.
        # Gate the pupil measurement when the cornea is occluded.
        eye.append(np.clip((height-2.1)*1.26,0.,10.))
        iris.append(e['iris'])
    gaze=np.mean(iris,axis=0)
    return dict(profile=profile,width=width,area=coverage,lids=np.array(eye),
                gaze=np.clip([(gaze[0]+.01)*112.,(gaze[1]-.069)*166.],[-12.,-11.],[12.,11.]))


def measurements(k,d,observations):
    R=register(k,d['base'])[0]
    rows=[]
    for i,(r,t) in enumerate(d['rotations']):
        axes=R.T@r.T
        def world(p):
            return (np.asarray(p)@R.T-t)@r.T
        rows.append([targets(values[i],cam,axes,world) if values[i] is not None else None
                    for cam,values in observations.values()])
    return rows


def design(measures,driver):
    rest=driver.measure(driver.p)
    base=np.array([[r['lip_mm'],r['width_mm'],0.,*r['lid_mm'],0.,0.] for r in measures])
    lo=base.copy();hi=base.copy()
    lo[:,0]=.20;hi[:,0]=11.
    lo[:,1]-=5.;hi[:,1]+=6.
    lo[:,2:]=[-2.,0.,0.,-12.,-12.]
    hi[:,2:]=[2.,*np.add(rest['lid_mm'],.48),12.,8.]
    return base,lo,hi


def knots(base,rows,mask):
    # Acceleration target is derived only from available image constraints.
    # Missing photo times use interpolation of neighbouring targets.
    guide=base.copy()
    for i,b in enumerate(rows):
        if not mask[i]:continue
        front=b[0]
        guide[i,0]=max(.2,front['profile'][4])
        guide[i,1]=front['width']
        guide[i,3:5]=front['lids']
        if np.mean(front['lids'])>2.:
            guide[i,5:]=front['gaze']
    idx=np.flatnonzero(mask)
    require(len(idx)>3 and mask[0] and mask[-1],'No interpolation support')
    for j in range(guide.shape[1]):
        guide[:,j]=np.interp(np.arange(len(guide)),idx,guide[idx,j])
    return guide


def constrain(x,lo,hi,step):
    result=np.clip(x,lo,hi)
    # Bound angular speed without wrapping the last frame to the first.
    for seq in (result,result[::-1]):
        for prev,row in zip(seq,seq[1:]):
            v=row[5:]-prev[5:]
            row[5:]=prev[5:]+v*min(1.,step/max(1.e-9,np.linalg.norm(v)))
    return result


def system(base,rows,mask,times,lo,hi,areas=None,cfg=CFG):
    dim=len(FIELDS)
    t=len(rows)
    reg=np.asarray(cfg['anchor'])
    a=np.diag(np.tile(reg,t))
    b=(base/SIGMA*reg).reshape(-1)
    guide=knots(base,rows,mask)
    guide=np.clip(guide,lo,hi)
    for i,cases in enumerate(rows):
        if not mask[i]:continue
        sx=slice(i*dim,(i+1)*dim)
        def fit(coeff,target,weight):
            q=np.asarray(coeff)*SIGMA
            a[sx,sx]+=weight*np.outer(q,q)
            b[sx]+=weight*target*q
        for j,(r,w) in enumerate(zip(cases,cfg['image_weights'],strict=True)):
            # Pairs on the inner contour, not just the centre gap. Downweight
            # the lateral samples where a smile can occlude a corner.
            for h,v in zip(PROFILE,r['profile']):
                fit([h,0,0,0,0,0,0],v,w*(.40 if h<.9 else .72))
            fit([0,1.,0,0,0,0,0],r['width'],w/2.8**2)
            for side,v in enumerate(r['lids']):
                u=np.eye(dim)[3+side]
                fit(u,v,w*(1.7 if j==0 else .59))
            # A camera-specific gaze origin would require a fixation target.
            # Use only the near-frontal iris offset relative to the eye corners.
            if j==0 and np.mean(r['lids'])>2.:
                for c,v in enumerate(r['gaze']):fit(np.eye(dim)[5+c],v,1.2/25.)
            if areas is not None:
                intercept,slope=areas[i]
                fit(slope,r['area']-intercept,cfg['area_weight']*w/(22.**2))
        # High confidence seals are active constraints even on a fast transient.
        if cases[0]['profile'][4]<.68 and cases[1]['profile'][4]<1.5:
            fit(np.eye(dim)[0],.20,125.)
        for j in range(2):
            if cases[0]['lids'][j]<.72 and np.mean(cases[0]['lids'])<1.15:
                fit(np.eye(dim)[3+j],0.,96.)
    d1,d2=derivatives(times)
    for mat,weight in [(d1,cfg['velocity']),(d2,cfg['acceleration'])]:
        a+=weight*np.kron(mat.T@mat,np.eye(dim))
    g=cfg['observed_acceleration']*np.kron(d2.T@d2,np.eye(dim))
    a+=g
    b+=g@(guide/SIGMA).ravel()
    # Active-set refinement. Solve free coordinates again after each bound.
    low,high=(v.ravel() for v in (lo/SIGMA,hi/SIGMA))
    x=linear(a,b,assume_a='pos')
    for _ in range(12):
        z=np.clip(x,low,high)
        grad=a@z-b
        fixed=((z==low)&(grad>=0.))|((z==high)&(grad<=0.))
        free=~fixed
        if not free.any():break
        v=z.copy()
        v[free]=linear(a[np.ix_(free,free)],(b-a[:,fixed]@z[fixed])[free],assume_a='pos')
        if np.max(abs(v-x))<1.e-8:break
        x=v
    return constrain(x.reshape(t,dim)*SIGMA,lo,hi,cfg['angular_step'])


def drive(driver,q,x):
    rays=np.asarray(driver.measure(driver.p)['gaze_deg'])+x[5:]
    return driver.drive(q,lip_mm=x[0],width_mm=x[1],teeth_mm=x[2],lid_mm=x[3:5],gaze_deg=rays)


class Enamel:
    """Frontal z test, covering the moving mouth on a 0.4 mm grid."""
    def __init__(self,driver):
        p=driver.p
        f=driver.f
        use=(abs(p[:,0])<46.)&(abs(p[:,1]+31.)<38.)&(p[:,2]>-72.)
        teeth=np.zeros(len(p),bool)
        teeth[driver.teeth]=True
        self.f=f[(use|teeth)[f].any(1)]
        self.teeth=f[teeth[f].all(1)]

    def area(self,q):
        a=q*2.5
        a[:,1]+=32.*2.5
        shell=raster(a,self.f,74)[:,:,2]
        crown=raster(a,self.teeth,74)[:,:,2]
        return float(np.sum(np.isfinite(crown)&(crown==shell))*.16)

    def tangent(self,driver,frame,x,lo,hi):
        value=self.area(drive(driver,frame,x)[0])
        gradient=np.zeros_like(x)
        # Visibility changes with jaw aperture and vertical dental seating.
        for j,span in [(0,1.45),(2,1.6)]:
            left=x.copy();right=x.copy()
            left[j]=max(lo[j],x[j]-span)
            right[j]=min(hi[j],x[j]+span)
            delta=self.area(drive(driver,frame,right)[0])-self.area(drive(driver,frame,left)[0])
            gradient[j]=delta/(right[j]-left[j])
        return value-float(gradient@x),gradient


def solve(driver,positions,d,inputs,mask):
    rows=measurements(driver.k,d,inputs)
    base,lo,hi=design([driver.measure(q) for q in positions],driver)
    plain=system(base,rows,mask,d['times'],lo,hi)
    enamel=Enamel(driver)
    areas=[enamel.tangent(driver,q,x,l,h) if ok else None
           for q,x,l,h,ok in zip(positions,plain,lo,hi,mask)]
    result=system(base,rows,mask,d['times'],lo,hi,areas)
    states=[];stats=[]
    for q,x,a in zip(positions,result,plain):
        posed,r=drive(driver,q,x)
        states.append(posed)
        stats.append(dict(r,prior_area=enamel.area(q),predicted_area=enamel.area(posed),
                          no_area_term=enamel.area(drive(driver,q,a)[0])))
    require(np.isfinite(states).all() and np.isfinite(result).all(),'Nonfinite trajectory')
    return np.stack(states),dict(fields=FIELDS,params=result.tolist(),before=base.tolist(),
        without_area=plain.tolist(),realized=stats,mask=mask.tolist(),config=CFG)

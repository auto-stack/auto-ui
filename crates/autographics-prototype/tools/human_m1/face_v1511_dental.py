"""Registered V15.11 enamel. Sculpt once in rest coordinates, then transport rigidly."""
from pathlib import Path

import numpy as np

from face_v6_finish import area_vector
from face_v6_stats import rigid
from mv_measure import read_json,digest
from surface import smooth
from verify import require

SPEC=Path(__file__).with_suffix('.at')
SETUP=read_json(SPEC)
ARRAYS={'width_mm':(6,3.,10.),'gap_mm':(5,.02,.30),'edge_mm':(6,-1.6,1.6),'tilt_mm':(6,-.35,.35)}
SCALARS={'shift_mm':(-.5,.5),'bend':(0.,.05),'tuck_mm':(-.3,.5),'roll_mm':(0.,.45),'softness':(0.,1.4)}


def validate(cfg):
    require(isinstance(cfg,dict) and set(cfg)==set(ARRAYS)|set(SCALARS),'Unexpected arch parameters')
    for name,(length,low,high) in ARRAYS.items():
        row=cfg[name]
        require(isinstance(row,list) and len(row)==length and
                all(type(v) in (int,float) and low<=v<=high for v in row),'Invalid '+name)
    for name,(low,high) in SCALARS.items():
        require(type(cfg[name]) in (int,float) and low<=cfg[name]<=high,'Invalid '+name)


def arch(points,parts,upper,cfg):
    validate(cfg)
    w=cfg['width_mm']
    gaps=cfg['gap_mm']
    mid=.5*(points[parts[2],0].max()+points[parts[3],0].min())+cfg['shift_mm']
    # Place both arches in monotonically ordered, disjoint mesial/distal bands.
    origin=mid-sum(w[:3])-sum(gaps[:2])-.5*gaps[2]
    for i,ids in enumerate(parts):
        x,y,z=points[ids].T
        order=min(abs(i-2),abs(i-3))
        u=(x-x.min())/np.ptp(x)
        v=(y-y.min())/np.ptp(y)
        h=1.-v if upper else v
        distal=u if i>=3 else 1.-u
        edge=smooth(.52,.99,h)
        # Slightly broader contacts than the former rectangular shell.
        x1=origin+w[i]*(u+.16*u*(1.-u)*(2.*u-1.)*smooth(.18,.72,h))
        # Roll the distal corners and leave a lower central cusp on the canine.
        profile=(.23,.36,.60)[order]*smooth(.57,1.,distal)
        profile+=(.06,.18,.44)[order]*smooth(.41,.0,distal)
        tip=(.07,-.04,-.09)[order]*np.sin(np.pi*distal)
        dy=cfg['edge_mm'][i]+cfg['tilt_mm'][i]*(u-.5)
        dy+=(1. if upper else -1.)*cfg['softness']*(profile+tip)
        # Bow the labial wall and recede naturally toward the canine return.
        curvature=cfg['bend']*((x1-mid)**2-x*x)
        face=np.sin(np.pi*h)*np.sin(np.pi*u)-.36*edge
        dz=cfg['roll_mm']*face-curvature-cfg['tuck_mm']
        points[ids]=np.column_stack((x1,y+dy*edge,z+dz))
        origin+=w[i]+(gaps[i] if i<5 else 0.)


def reference(driver):
    require(SETUP['version']=='15.11' and driver.k in ('f1','m1'),'Unregistered dental actor')
    p=driver.p.copy()
    for name,parts in (('upper',driver.parts[:6]),('lower',driver.parts[6:])):
        arch(p,parts,name=='upper',SETUP[driver.k][name])
    tri=driver.f[np.isin(driver.f,driver.teeth).all(1)]
    a,b=[area_vector(q,tri) for q in (driver.p,p)]
    projected=np.sum(a*b,axis=1)/np.sum(a*a,axis=1)
    require(np.min(projected)>.36 and np.max(projected)<1.8,'Inverted crown profile')
    return p


def calibrate(driver,positions):
    """Map a sequence of absolute bare poses, including neutral and isolated endpoints."""
    q=np.asarray(positions,float)
    require(q.ndim==3 and q.shape[1:]==driver.p.shape and len(q)>0 and np.isfinite(q).all(),
            'Invalid dental poses')
    p=reference(driver)
    out=q.copy()
    fit=[]
    for ids in (driver.upper,driver.lower):
        errors=[]
        for source,dest in zip(q,out):
            if np.array_equal(source[ids],driver.p[ids]):
                dest[ids]=p[ids]
                errors.append(0.)
            else:
                r,t=rigid(driver.p[ids],source[ids])
                residual=driver.p[ids]@r+t-source[ids]
                errors.append(float(np.sqrt(np.mean(np.sum(residual**2,axis=1)))))
                dest[ids]=p[ids]@r+t
        fit.append(max(errors))
    return out,dict(recipe=digest(SPEC),frames=len(q),input_arch_rms_mm=fit,
        neutral_max_shift_mm=float(np.linalg.norm(p[driver.teeth]-driver.p[driver.teeth],axis=1).max()),
        widths_mm=[float(np.ptp(p[ids,0])) for ids in driver.parts],
        height_mm=[float(np.ptp(p[ids,1])) for ids in driver.parts])

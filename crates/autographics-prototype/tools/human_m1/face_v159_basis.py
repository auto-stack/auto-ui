"""Local spatial modes, joint curve fitting and low-rank AGE animation compilation.

All inputs use consistent model millimetres. No test-surface values beyond the
specified controls are needed for fitting. Derivatives use actual sample times.
"""
from pathlib import Path
import numpy as np
from scipy.linalg import eigh
from scipy.spatial.distance import cdist

from face_v158_paired import sample_indices
from mv_measure import read_json
from surface import smooth
from verify import require

SPEC=Path(__file__).with_suffix('.at')
SETUP=read_json(SPEC)


def check(cfg):
    require(set(cfg)==set(SETUP) and cfg['version']=='15.9' and type(cfg['centers']) is int
            and 24<=cfg['centers']<=256 and type(cfg['max_modes']) is int
            and 1<=cfg['max_modes']<=15,'Invalid basis size')
    for name,a,b in [('radius',6.,22.),('ridge',1.e-5,1.),('adjacency',0.,2.),
                     ('temporal',0.,2.),('limit_mm',1.,20.),('retained',.9,1.)]:
        require(type(cfg[name]) in (float,int) and a<=cfg[name]<=b,'Invalid '+name)


def derivatives(times):
    t=np.asarray(times,dtype=float)
    require(t.ndim==1 and len(t)>=3 and np.isfinite(t).all() and np.all(np.diff(t)>0),
            'Missing sequence or non-monotonic times')
    # Dimensionless time unit = one nominal frame interval in this capture.
    h=np.diff(t)
    h/=np.median(h)
    d=np.diff(np.eye(len(t)),axis=0)/h[:,None]
    return d,2.*np.diff(d,axis=0)/(h[1:]+h[:-1])[:,None]


def window(points):
    x,y,z=np.asarray(points).T
    return (smooth(76.,51.,abs(x))*smooth(-93.,-65.,y)*smooth(83.,53.,y)*smooth(-75.,-43.,z))


class Basis:
    def __init__(self,neutral,eligible,cfg=SETUP):
        check(cfg)
        self.cfg=cfg
        neutral=np.asarray(neutral,float)
        require(neutral.ndim==2 and neutral.shape[1]==3 and np.isfinite(neutral).all()
                and eligible.shape==(len(neutral),),'Invalid neutral skin')
        self.ids=sample_indices(neutral,eligible&(window(neutral)>.55),cfg['centers'])
        self.centers=neutral[self.ids]
        d=cdist(self.centers,self.centers)
        require(np.partition(d,1,axis=0)[1].min()>.05,'Coincident controls')
        # Link only nearby patches. A graph penalty discourages adjacent
        # tissue regions from pulling apart. Uniform motion has zero cost.
        g=np.exp(-.5*(d/14.)**2)*(d<26.)
        np.fill_diagonal(g,0.)
        self.graph=(np.diag(g.sum(1))-g)/max(g.sum(1).mean(),1.)
        self.K=len(self.centers)

    def design(self,points):
        points=np.asarray(points,float)
        require(points.ndim==2 and points.shape[1]==3 and np.isfinite(points).all(),'Bad sampling positions')
        out=np.empty((len(points),self.K),dtype=float)
        mask=window(points)
        for i in range(0,len(points),4096):
            s=slice(i,i+4096)
            w=np.exp(-cdist(points[s],self.centers,'sqeuclidean')/(2.*self.cfg['radius']**2))
            out[s]=w*(mask[s]/(.015+w.sum(1)))[:,None]
        return out

    def fit(self,design,measurements,times,temporal=True):
        d=np.asarray(design,float)
        obs=np.asarray(measurements,float)
        require(d.ndim==2 and d.shape[1]==self.K and obs.shape==(len(times),len(d),3)
                and np.isfinite(obs).all() and np.isfinite(d).all() and len(d)>10,'Invalid motion constraints')
        _,deriv=derivatives(times)
        a=d.T@d+self.cfg['ridge']*np.eye(self.K)+self.cfg['adjacency']*self.graph
        lam,u=eigh(a)
        eta,v=eigh(deriv.T@deriv)
        # Diagonalize both halves of the Sylvester equation. One bounded
        # offline solve, with natural end conditions and no wrapped frames.
        temporal_weight=self.cfg['temporal'] if temporal else 0.
        denom=lam[None,:]+temporal_weight*np.maximum(eta[:,None],0.)
        coeff=np.stack([v@(((v.T@x.T)@d@u)/denom)@u.T for x in obs.transpose(2,1,0)],axis=2)
        limit=self.cfg['limit_mm']
        length=np.linalg.norm(coeff,axis=2)
        coeff*=np.minimum(1.,limit/np.maximum(length,1.e-9))[...,None]
        require(np.isfinite(coeff).all(),'Unstable basis')
        return coeff


def compress(curves,cfg=SETUP):
    """Compress the observed trajectory, not the reusable spatial basis."""
    check(cfg)
    require(curves.ndim==3 and curves.shape[2]==3 and len(curves)>=3 and np.isfinite(curves).all(),
            'Invalid coefficient trajectory')
    q=curves.reshape(len(curves),-1)
    left,s,right=np.linalg.svd(q,full_matrices=False)
    total=float(s@s)
    cumulative=np.cumsum(s**2)
    count=min(cfg['max_modes'],len(s),int(np.searchsorted(cumulative,total*cfg['retained']))+1)
    times=left[:,:count].copy()
    modes=right[:count]*s[:count,None]
    for i,row in enumerate(times.T):
        # Fix sign and scale, including the zero-motion case.
        top=row[np.argmax(abs(row))]
        times[:,i]/=top
        modes[i]*=top
    times=times.astype('<f4')
    modes=modes.reshape(count,-1,3)
    return times,modes,dict(rank=count,energy=float(cumulative[count-1]/total) if total else 1.,
           coefficient_rmse=float(np.mean((times@modes.reshape(count,-1)-q)**2)**.5))

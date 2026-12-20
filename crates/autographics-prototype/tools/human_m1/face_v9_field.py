"""Sparse cubic identity field in the calibrated millimetre frame."""
from pathlib import Path

import numpy as np
from scipy import sparse as sp
from scipy.ndimage import map_coordinates
from scipy.sparse.linalg import spsolve

from face_v9_inputs import POINTS,raster
from mv_measure import read_json
from surface import smooth
from verify import require

CONFIG=Path(__file__).with_name('face_v9.at')


def partition(x,y,c):
    """Hold out spatial tiles, not iid samples from adjacent subpixel rays."""
    h=c['tile_mm']
    return (np.floor(x/h)+3*np.floor(y/h))%c['modulus']==c['fold']


def design(xy,c):
    # Cardinal cubic B-splines. Extrapolation is disabled in the fitter.
    h=c['half']
    w=2*h+1
    t=np.asarray(xy)/c['pitch_mm']+h
    i=np.floor(t).astype(int)
    u=t-i
    require(i.min()>=1 and i.max()<=w-3,'Outside control net')
    a=np.stack([(1-u)**3,4.-6*u*u+3*u**3,1+3*u+3*u*u-3*u**3,u**3],axis=-1)/6.
    col=i[:,0]+w*i[:,1]
    off=np.arange(-1,3)
    ids=col[:,None,None]+off[:,None]*w+off
    v=a[:,1,:,None]*a[:,0,None,:]
    return sp.csr_matrix((v.ravel(),ids.ravel(),np.arange(len(xy)+1)*16),shape=(len(xy),w*w))


def solve(xy,y,weights,c,huber=None,steps=1):
    A=design(xy,c)
    w=c['half']*2+1
    d=sp.diags([1.,-2.,1.],[0,1,2],shape=(w-2,w),format='csr')
    bend=d.T@d
    reg=c['ridge']*sp.eye(w*w)+c['bend']*sp.kronsum(bend,bend)
    weights=np.asarray(weights,float)
    wt=weights
    for _ in range(steps):
        a=A.multiply(wt[:,None])
        coef=spsolve((A.T@a+reg).tocsc(),a.T@y)
        if huber:
            wt=weights*np.minimum(1.,huber/np.maximum(1.e-8,abs(A@coef-y)))
    return coef.reshape(w,w,-1)


def sample(q,coef,step):
    coord=q[:,:2].T[::-1]/step+len(coef)//2
    return np.column_stack([map_coordinates(net,coord,mode='nearest',order=3,prefilter=False)
                            for net in coef.transpose(2,0,1)])


def window(q):
    x,y,z=q.T
    return (smooth(88.,55.,abs(x))*smooth(-103.,-68.,y)*smooth(126.,75.,y)*
            smooth(-114.,-58.,z))


def centres(q,ball):
    result=[]
    for side in (-1.,1.):
        samples=q[ball&(side*q[:,0]>0.)]
        require(len(samples)==2560,'Expected V8 globe rows')
        system=np.column_stack([2.*samples,np.ones(len(samples))])
        sol=np.linalg.lstsq(system,(samples**2).sum(1),rcond=None)[0]
        dist=np.linalg.norm(samples-sol[:3],axis=1)
        require(dist.min()>12. and dist.max()<15. and np.ptp(dist)<.001,'Non-spherical source')
        result.append(sol[:3])
    return np.array(result)


def warp(q,eyes,xy,z,c):
    keep=window(q)>0.
    p=q[keep]
    test=np.vstack([p,eyes])
    disp=np.zeros_like(test)
    disp[:,:2]=sample(test,xy,c['grid']['xy']['pitch_mm'])
    if z is not None:
        disp[:,2:]=sample(test+disp,z,c['grid']['z']['pitch_mm'])
    disp*=window(test)[:,None]
    # The globe and attached margins must undergo a single translation.
    # Blend towards the free field away from each orbit.
    for center,shift in zip(eyes,disp[len(p):]):
        r=np.linalg.norm(p-center,axis=1)
        w=smooth(c['eyes']['blend_mm'],c['eyes']['rigid_mm'],r)
        disp[:len(p)]+=w[:,None]*(shift-disp[:len(p)])
    result=q.copy()
    result[keep]+=disp[:len(p)]
    return result


def usable(q,f):
    x,y,z=q.T
    ok=(abs(x)<107.)&(abs(y)<108.)&(z>-113.)&(z<39.)
    return f[ok[f].all(1)]


def scan_mask(scan):
    x,y,z=scan.transpose(2,0,1)
    width=np.clip(60.+.69*np.minimum(y+30.,0.),23.,60.)
    return (abs(x)<width)&(y>-74.)&(y<76.)&(z>-75.)&(z<24.)


def fit(q,f,eye,points,scan,c):
    src,dst=[np.array([points[k][s] for k in POINTS]) for s in ('source','point')]
    weight=np.array([1./(1.+(points[k]['median_px']/10.)**2) for k in POINTS])
    # Pupil offsets may reflect gaze rather than shape. Trust the canthi more.
    weight[:2]*=.32
    weight[-1]*=.25
    require(np.isfinite(src).all() and np.isfinite(dst).all(),'Invalid landmarks')
    scale=c['control_unit_mm']
    def quantize(coef,limits):
        return np.rint(np.clip(coef,-limits,limits)/scale).astype(int)
    limits=np.array(c['limits_mm'])
    ctrl=quantize(solve(src[:,:2],np.clip((dst-src)[:,:2],-7.,7.),weight,c['grid']['xy']),limits[:2])
    moved=warp(q,eye,ctrl*scale,None,c)
    grid=raster(moved,usable(moved,f),len(scan)//2)
    x,y,z=grid.transpose(2,0,1)
    residual=scan[:,:,2]-z
    valid=scan_mask(scan)&np.isfinite(residual)&(abs(residual)<26.)
    train=valid&~partition(x,y,c['scan_split'])
    require(train.sum()>9500,'Training area incomplete')
    depth=c['depth']
    fitted=solve(grid[train,:2],residual[train],np.ones(train.sum()),c['grid']['z'],
                 depth['huber_mm'],depth['steps'])
    return dict(xy=ctrl.tolist(),z=quantize(fitted,limits[2]).tolist(),training_cells=int(train.sum()))


def controls(record,c):
    nets=[]
    for name,count,lim in [('xy',2,c['limits_mm'][:2]),('z',1,c['limits_mm'][2:])]:
        w=c['grid'][name]['half']*2+1
        raw=np.asarray(record[name],dtype=object)
        require(raw.shape==(w,w,count) and all(type(v) is int for v in raw.flat),
                'Controls must be integer ticks')
        co=np.array(record[name])
        bounds=np.asarray(lim)/c['control_unit_mm']
        require(co.shape==(w,w,count) and co.dtype.kind=='i' and
                np.all((co>=-bounds)&(co<=bounds)),'Invalid control values '+name)
        nets.append(co*c['control_unit_mm'])
    return nets

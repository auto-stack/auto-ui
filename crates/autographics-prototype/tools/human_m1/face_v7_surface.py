"""V7 measured normal relief and paired-scan displacement on actual V6 vertices."""
from functools import lru_cache
from pathlib import Path

import numpy as np
from scipy.spatial import cKDTree

from face_v6_external import prepare,sample_surface
from face_v6_scan import load_dense_scans
from face_v7_dense import dense
from nose_scan import project
from nose_v5_holdout import rigid
from surface import smooth,normalize
from verify import require


@lru_cache(maxsize=1)
def scan(path):
    """Keep the high density triangles for the final projection, never the colours."""
    (p,f,meta),=load_dense_scans(path).values()
    train,_,_=sample_surface(p,f)
    good=(abs(p[:,0])<48.)&(p[:,1]>-48.)&(p[:,1]<24.)&(p[:,2]>-50.)
    f=f[good[f].all(1)]
    a,b,c=p[f].transpose(1,0,2)
    v=np.cross(b-a,c-a)
    ids,rev=np.unique(f[normalize(v)[:,2]>.08].ravel(),return_inverse=True)
    return train,p[ids],rev.reshape(-1,3),meta["sha256"]


def smooth_patch(p,d,w,scale):
    """Normalized Euclidean kernels on the visible sheet only."""
    pairs=cKDTree(p).sparse_distance_matrix(cKDTree(p),3*scale,output_type="coo_matrix")
    i,j=pairs.row,pairs.col
    weight=w[j]*np.exp(-.5*(pairs.data/scale)**2)
    return np.bincount(i,weight*d[j])/np.maximum(.00001,np.bincount(i,weight))


def measured(m,path):
    """Resolve broad anatomy from statistical data, short-scale relief from the scanner."""
    (x,n,area),src,tri,stamp=scan(Path(path))
    ids,p,_,training=prepare(m)
    rot,shift=rigid(x,n,area,p,training)
    origin=m.p[ids[0]]-p[0]
    a,y,z=m.a,m.y,m.z
    # Avoid double surfaces at the lining and roll-off to the interior.
    side=smooth(m.root[0]-.45,m.root[0]+3.5,a)*smooth(44.,36.,a)*smooth(-30.,-17.,z)
    center=smooth(12.,6.,a)*smooth(m.sn-1.6,m.sn-4.2,y)*smooth(-1.,2.,z)
    support=np.maximum(side,center)*smooth(m.seam+3.,m.seam+7.,y)*smooth(9.,1.,y)*m.head
    keep=m.unique[support[m.unique]>0.]
    target=m.p[keep]
    goal,ns,index=project(rot.apply(src)+shift+origin,tri,target)
    geom=m.neutral_ns[keep]
    agreement=(geom*ns).sum(1)
    error=goal-target
    gap=(error*geom).sum(1)
    w=smooth(.3,.87,agreement)*smooth(6.,2.,np.linalg.norm(error,axis=1))*smooth(.08,.42,geom[:,2])
    require((w>.3).sum()>150,"Poor scan registration")
    fine=smooth_patch(target,gap,w,1.0)
    coarse=smooth_patch(target,gap,w,4.2)
    height=.37*np.tanh((.73*(fine-coarse)+.084*fine)/.37)
    height*=smooth(.0,.52,w)*support[keep]
    delta=np.zeros_like(m.p)
    delta[keep]=geom*height[:,None]
    # Share the same displacement at each texture seam.
    delta=delta[m.unique][m.weld]
    mask=abs(height)>.0001
    require(mask.sum()>100 and np.isfinite(delta).all(),"No measured relief")
    data=dict(source_sha256=stamp,source_triangles=len(tri),mapped_triangles=int(len(np.unique(index[mask]))),
              support=int(mask.sum()),peak_mm=float(abs(height).max()),rms_mm=float(np.sqrt(np.mean(height[mask]**2))))
    return delta,data


def transfer(m,lab):
    rest,action,stats=dense(m,lab)
    shape,proof=measured(m,Path(lab).parent/"face-v6-scans")
    return rest,action,shape,dict(paired=stats,measured=proof)

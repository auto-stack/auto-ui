"""Symmetric cylindrical facial model. Registered neutral training surfaces only."""
from functools import lru_cache
from hashlib import sha256
from pathlib import Path
import numpy as np
from scipy.ndimage import gaussian_filter,map_coordinates
from face_v6_donors import load_group,GROUPS
from face_v6_model import surface_component,rotate
from face_v8_calibration import raster
from face_v8_topology import geometric
from face_v12_projection import mesh,ROWS
from nose_v5_mesh import parse,channel,repack
from nose_views import CENTRES
from surface import smooth,normalize
from verify import require
from mv_measure import read_json,digest

CONFIG=Path(__file__).with_suffix('.at')
# Polar coordinates about a vertical axis through (x,z)=(0,-74) mm
# in the pinned, nose-relative frame. One degree per bin.
YS=np.arange(-64,57)
AZ=np.arange(81)
RANK=10


def polar(q):
    x,y,z=q.T
    return np.stack([np.degrees(np.arctan2(x,z+74.)),y,np.hypot(x,z+74.)],1)


def chart(q,f):
    # Linearly interpolate vertex radii in the chart. Remove the seam
    # behind the head before rasterization. The two sides share modes.
    t=polar(q)
    keep=(np.abs(t[:,0])<104.)&(t[:,2]>8.)
    raw=raster(t,f[keep[f].all(1)],82)[YS+82,:,2]
    a,b=raw[:,82+AZ],raw[:,82-AZ]
    return (a+b)*.5


def factors(stack,rank=RANK):
    require(stack.ndim==3 and 0<rank<len(stack),'Bad shape training matrix')
    support=np.isfinite(stack).sum(0)
    valid=support>=np.ceil(.9*len(stack))
    require(valid.sum()>.7*valid.size,'Insufficient joint coverage')
    samples=stack[:,valid]
    median=np.nanmedian(samples,0)
    data=np.where(np.isfinite(samples),samples,median)
    mean=data.mean(0)
    x=data-mean
    # Snapshot PCA, with signs pinned to each mode's largest entry.
    eigen,left=np.linalg.eigh(x@x.T/(len(stack)-1))
    vals=eigen[::-1][:rank]
    require(vals[-1]>1.e-6,'Rank deficient training set')
    components=left[:,::-1][:,:rank].T@x/np.sqrt(len(stack)-1)
    signs=np.sign(components[np.arange(rank),abs(components).argmax(1)])
    components*=signs[:,None]
    return dict(mean=mean,valid=valid,modes=components,sd=np.sqrt(vals),
                explained=float(vals.sum()/eigen.sum()),samples=len(stack))


@lru_cache(maxsize=1)
def train(work):
    group=load_group(work/'face-v6-donors','train')
    require(tuple(group)==GROUPS['train'] and len(group)==40,'Wrong identity split')
    a=np.stack([chart(p,f) for p,f,meta in group.values()])
    model=factors(a)
    model['source']=sha256(''.join(meta['sha256'] for p,f,meta in group.values()).encode()).hexdigest()
    return model


def infer(model,observed,ridge,retain,override=None):
    """Regularized conditional estimate. Mode values are in training standard deviations."""
    valid=model['valid']
    data=observed[valid]
    m=model['modes'].T
    y,az=np.broadcast_arrays(YS[:,None],AZ)
    mask=np.isfinite(data)&(az[valid]>20)&(az[valid]<76)&(y[valid]>-54)&(y[valid]<48)
    require(mask.sum()>2500,'Insufficient actor coverage')
    # Huber reweighting limits the influence of residual registration
    # errors. Regularization is invariant to the sample grid density.
    a=m[mask]
    b=data[mask]-model['mean'][mask]
    c=np.zeros(a.shape[1])
    for _ in range(5):
        weight=np.minimum(1.,3./np.maximum(abs(a@c-b),1.e-6))
        gram=a.T*weight
        c=np.linalg.solve(gram@a+np.eye(len(c))*ridge*len(a),gram@b)
        c=np.clip(c,-2.0,2.0)
    coef=c*retain if override is None else np.asarray(override,float)
    require(coef.shape==c.shape and np.isfinite(coef).all() and max(abs(coef))<=2.,'Unsafe face mode')
    residual=np.zeros(valid.shape)
    diff=model['mean']+m@coef-data
    residual[valid]=np.where(np.isfinite(diff),diff,0.)
    confidence=valid&np.isfinite(observed)
    return residual,confidence,coef


def displacement(q,skin,field,confidence,recipe):
    t=polar(q)
    a,y,r=t.T
    u=abs(q[:,0])
    smoothfield=gaussian_filter(field,(5.,5.))
    fraction=gaussian_filter(confidence.astype(float),(5.,5.))
    amplitude=smoothfield/np.maximum(fraction,.65)
    coords=np.stack([y-YS[0],abs(a)])
    d=map_coordinates(amplitude,coords,order=1)
    # Bands taper before the atlas boundary and the skull base. Exclude
    # both moving lids, the mouth inserts, nostrils and the scalp.
    gate=skin*smooth(-64.,-47.,y)*smooth(56.,31.,y)*smooth(80.,66.,abs(a))
    gate*=smooth(17.,36.,u)
    gate*=1.-smooth(26.,14.,abs(y-44.))*smooth(58.,48.,u)
    gate*=1.-smooth(29.,15.,abs(y+28.))*smooth(39.,25.,u)
    gate*=smooth(28.,46.,r)
    gain=recipe['lower']+(recipe['upper']-recipe['lower'])*smooth(0.,22.,y)
    cap=recipe['cap_mm']
    move=cap*np.tanh(gain*d/cap)*gate
    angle=np.radians(a)
    return np.stack([np.sin(angle)*move,np.zeros_like(move),np.cos(angle)*move],1)


def solve(work,k,p,f,skin,params=None):
    cfg=read_json(CONFIG)[k] if params is None else params
    require(0<=cfg['retain']<=1 and .1<=cfg['ridge']<=10 and 0<cfg['cap_mm']<=5.
            and all(0<=cfg[n]<=1. for n in ('lower','upper')),'Invalid shape configuration')
    model=train(work)
    q=p-p[ROWS['tip']]
    base=chart(q,f)
    field,confidence,c=infer(model,base,cfg['ridge'],cfg['retain'],cfg.get('modes'))
    move=displacement(q,skin,field,confidence,cfg)
    length=np.linalg.norm(move,axis=1)
    require(np.isfinite(move).all() and not np.any(move[~skin]) and length.max()<=cfg['cap_mm'],
            'Unbounded transfer')
    stats=dict(rank=RANK,training=model['source'],count=model['samples'],explained=model['explained'],
               supported=int(model['valid'].sum()),used=int(confidence.sum()),scales=model['sd'].tolist(),
               modes=c.tolist(),params=cfg,config=digest(CONFIG),max_mm=float(length.max()),
               rows=int((length>.01).sum()))
    return move,stats


def register(q,cfg):
    """Separate nose-relative shape from the facial block's position on the cranium.

    Carry inserts, eye shells, brow and lashes with the skin. The transition
    between the two depths sits above the mouth and below the moving lids.
    """
    x,y,z=q.T
    low,high=cfg['lower_z'],cfg['upper_z']
    require(max(abs(low),abs(high))<=3. and abs(high-low)<=2.,'Unsafe depth calibration')
    gate=smooth(-107.,-59.,z)*smooth(-108.,-65.,y)*smooth(97.,62.,y)
    return gate*(low+(high-low)*smooth(-8.,23.,y))


def bake(work,k,blob,*,params=None):
    p,f=mesh(blob,k)
    doc,buf=parse(blob)
    pr=doc['meshes'][0]['primitives'][0]
    attrs=pr['attributes']
    skin,unique,weld=surface_component(p,f,520)
    n=channel(doc,buf,attrs['NORMAL']).astype(float)
    shift,stats=solve(work,k,p,f,skin,params=params)
    def warp(coords):
        out=coords+shift
        out[:,2]+=register(coords-p[ROWS['tip']],stats['params'])
        return out
    q=warp(p)
    stats['total_max_mm']=float(np.linalg.norm(q-p,axis=1).max())
    def update(x,y,normal):
        return rotate(geometric(x,f,weld,unique),geometric(y,f,weld,unique),normal)
    rest=update(p,q,n)
    origin=np.array(CENTRES[k])*1000.
    out={attrs['POSITION']:((q+origin)*.001).astype('<f4'),attrs['NORMAL']:rest.astype('<f4')}
    for t in pr['targets']:
        movement=channel(doc,buf,t['POSITION']).astype(float)*1000.
        old=normalize(n+channel(doc,buf,t['NORMAL']))
        pose=warp(p+movement)
        shade=update(p+movement,pose,old)
        out[t['POSITION']]=((pose-q)*.001).astype('<f4')
        out[t['NORMAL']]=(shade-rest).astype('<f4')
    doc['asset']['copyright']+=' AGE V13. Statistical cheek and jaw transfer, new normals.'
    return repack(doc,buf,out),stats

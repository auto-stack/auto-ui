"""Smooth depth extension from the V15.6 AU0 surface into the lower face."""
from hashlib import sha256
from pathlib import Path
import numpy as np
from scipy.ndimage import gaussian_filter as blur, map_coordinates, spline_filter

from bake import WORK
from face_v6_finish import area_vector
from face_v6_model import rotate, surface_component
from face_v8_topology import geometric
from face_v8_calibration import raster
from face_v10_motion import marks
from face_v12_projection import mesh
from face_v155 import folder as v155
from face_v155_base import register, warp_depth
from face_v155_basis import ANCHORS, KEYS
from mv_measure import digest,read_json
from nose_v5_mesh import parse,channel,repack
from surface import normalize,smooth
from verify import require

ROOT=WORK/'face-v15-7-lab'
OLD=WORK/'face-v15-6-lab'
PLAN=read_json(Path(__file__).with_name('face_v157.at'))
LIMITS=dict(chin=(0.,.85),jaw=(0.,.65),mouth=(0.,.45),lift=(0.,4.),width=(-2.,2.),inset=(0.,3.))
ACTORS=('f1','m1')


def config(k,limited=False):
    result={key:PLAN[k][key] for key in LIMITS}
    if limited:
        result.update(chin=0.,jaw=0.,lift=0.,width=0.,inset=0.)
    return result


def check(cfg):
    require(isinstance(cfg,dict) and set(cfg)-{'guard'}==set(LIMITS) and
            type(cfg.get('guard',False)) is bool and
            all(type(cfg[n]) in (float,int) and lo<=cfg[n]<=hi for n,(lo,hi) in LIMITS.items()),
            'Invalid jaw controls')


def surface(k):
    file=OLD/'basis'/k/(k+'.glb')
    require(digest(file)==PLAN[k]['surface'],'Statistical mesh changed')
    doc,data=parse(file.read_bytes())
    pr=doc['meshes'][0]['primitives'][0]
    p=channel(doc,data,pr['attributes']['POSITION']).astype(float)*1000.
    f=channel(doc,data,pr['indices']).reshape(-1,3)
    motion=channel(doc,data,pr['targets'][0]['POSITION']).astype(float)*1000.
    return p,f,motion


def registration(k,xy,p):
    # Use the same V15.4 frame in both generations. Avoid moving landmarks
    # together with the candidate as that can hide losses at the jaw.
    prior,_=mesh((v155(k,'old')/(k+'.glb')).read_bytes(),k)
    prior-=prior[marks()['tip']]
    return register(xy,prior[[marks()[n] for n in KEYS],:2],p[ANCHORS,:2])


def depth_field(p,f,k):
    target,faces,_=surface(k)
    chart=raster(p,f,84)
    x,y,z=chart.transpose(2,0,1)
    uv=registration(k,chart[:,:,:2].reshape(-1,2),target)
    desired=warp_depth(raster(target*2.,faces,160)[:,:,2]/2.,uv).reshape(x.shape)
    raw=desired-z
    # Reject rear-surface hits at the open edge of the statistical patch.
    use=(np.isfinite(raw)&(abs(raw)<12.)&(desired> -47.)&(z> -53.)&(abs(x)<52.)&(y<0.))
    inn=(abs(x)<14)&(y>=-58)&(y<=-46)
    require(use[inn].mean()>.95,'Missing chin coverage')
    def spread(a,b,sigma):
        return blur(a*b,sigma)/np.maximum(blur(b,sigma),1.e-8)
    raw=np.where(use,raw,0.)
    low=spread(raw,use.astype(float),4.2)
    robust=use/(1.+((raw-low)/3.)**2)
    field=spread(raw,robust,3.15)
    confidence=smooth(.015,.38,blur(use.astype(float),6.0))
    d=(.84*field+.16*field[:,::-1])*confidence
    return spline_filter(d,mode='nearest'),float(raw[inn].mean())


def shift(p,field,cfg,skin):
    ids=np.flatnonzero(skin & (abs(p[:,0])<66.) & (p[:,1]>-98.) & (p[:,1]<-5.) & (p[:,2]>-80.))
    x,y,z=p[ids].T
    a=abs(x)
    # Feather over the mandibular underside. Back of the neck, inserts
    # and nose are protected. Adjacent lips share the same spatial map.
    w=smooth(65.,46.,a)*smooth(-96.,-73.,y)*smooth(-78.,-44.,z)
    jaw=smooth(-28.,-50.,y)
    center=smooth(37.,12.,a)
    tip=smooth(-38.,-66.,y)
    lower=jaw*(cfg['chin']*center+cfg['jaw']*(1.-center))
    mouth=smooth(-9.,-21.,y)*smooth(-45.,-34.,y)*smooth(28.,22.,a)
    depth=map_coordinates(field,[y+84.,x+84.],order=3,prefilter=False,mode='nearest')
    dz=depth*(lower+cfg['mouth']*mouth*(1.-jaw))*smooth(-61.,-32.,z)
    dx=(cfg['width']*(x/14.)*np.exp(.5-.5*(x/14.)**2)*tip
        -cfg['inset']*np.tanh(x/20.)*np.exp(-((a-39.)/15.)**2)*jaw)
    dy=cfg['lift']*np.exp(-(a/22.)**2)*tip
    if cfg.get('guard'):
        # Preserve the central profile and lower envelope when adapting
        # only the tissue around the commissures on a shared neutral rig.
        dx*=0.
        dy*=0.
        dz*=smooth(8.,16.,a)*smooth(27.,22.,a)*smooth(-45.,-35.,y)
    shift=np.zeros_like(p)
    shift[ids]=w[:,None]*np.column_stack([dx,dy,dz])
    return shift


def bake(blob,k,cfg=None):
    require(k in ACTORS and sha256(blob).hexdigest()==PLAN[k]['skin'],'Wrong V15.6 source')
    cfg=config(k) if cfg is None else cfg
    check(cfg)
    p,f=mesh(blob,k)
    p-=p[marks()['tip']]
    skin,unique,weld=surface_component(p,f,520)
    field,signed=depth_field(p,f,k)
    def warp(q):
        return shift(q,field,cfg,skin)
    offset=warp(p)
    doc,buf=parse(blob)
    actor=doc['meshes'][0]
    pr=actor['primitives'][0]
    attr=pr['attributes']
    def read(i):
        return channel(doc,buf,i).astype(float)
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
    doc['asset']['copyright']+=' AGE V15.7 jaw and mouth transfer.'
    length=np.linalg.norm(actual,axis=1)
    return repack(doc,buf,patch),dict(controls=cfg,areas=rows,chin_signed_mm=signed,
        max_mm=float(length.max()),moved=int((length>.01).sum()),axis_mm=abs(actual).max(0).tolist())

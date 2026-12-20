"""Binocular convergence in camera space and separate V2 optical treatment."""
from pathlib import Path

import numpy as np

from face_v11 import TARGETS
from face_v12_eye import orbit, CHART
from face_v13_eye import GAZE, aim, CONFIG as PRIOR
from face_v13_eye_review import measure
from face_v153_lid import masks, socket
from face_v154_eye import BOX, optical_tile, read_texture, texture, CONFIG as BASE
from face_v156_eye import CONFIG as LAST
from mv_measure import read_json
from nose_v5_mesh import parse,channel,repack
from nose_views import CENTRES
from verify import require

CONFIG=Path(__file__).with_suffix('.at')
LIMITS=dict(distance_mm=(950.,1900.),height_mm=(-16.,16.),lift_deg=(-.5,4.),
            speech=(0.,1.),voluntary=(.85,1.25))
VOLUNTARY=('gaze','look_up','look_down')


def check(cfg):
    require(type(cfg) is dict and set(cfg)==set(LIMITS),'Unknown fixation controls')
    for key,(lo,hi) in LIMITS.items():
        require(type(cfg[key]) in (float,int) and lo<=cfg[key]<=hi,'Invalid '+key)


def goal(mid,cfg,name):
    if name=='blink':
        return None
    # A shared point maintains convergence. Keep speech/cheek activation
    # from inducing the same amount of drift as an intentional saccade.
    scale=cfg['voluntary'] if name in VOLUNTARY else cfg['speech']
    yaw,elevation=np.array(GAZE[name])*scale
    x,y=np.tan(np.radians([yaw,elevation+cfg['lift_deg']]))*cfg['distance_mm']
    return mid+[x,cfg['height_mm']+y,cfg['distance_mm']]


def bake(blob,k,config=None):
    require(k in ('f1','m1'),'Unknown human')
    cfg=read_json(CONFIG)[k]['fixation'] if config is None else config
    check(cfg)
    old=read_json(PRIOR)[k]
    doc,buf=parse(blob)
    mesh=doc['meshes'][0]
    pr,=mesh['primitives']
    require(doc['nodes'][0]['name']==k and mesh['extras']['targetNames']==list(TARGETS),
            'Expected a registered V15.6 head')
    attr=pr['attributes']
    uv=channel(doc,buf,attr['TEXCOORD_0'])
    eye,_=masks(uv)
    origin=np.array(CENTRES[k])*1000.
    pos=channel(doc,buf,attr['POSITION']).astype(float)*1000.-origin
    normal=channel(doc,buf,attr['NORMAL']).astype(float)
    centers=[]
    for side in (-1,1):
        ids=eye&(side*pos[:,0]>0.)
        c,r=socket(pos[ids])
        pole=ids&(pos[:,2]>c[2])&(np.linalg.norm(uv-CHART,axis=1)<.00002)
        require(pole.sum()==64 and ids.sum()==3584,'Unregistered optical pole')
        centers.append((ids,c,r,pole))
    mid=np.mean([c for _,c,_,_ in centers],axis=0)
    new={}
    points={}
    for name,item in zip(('rest',*TARGETS),(attr,*pr['targets'])):
        ip,inorm=item['POSITION'],item['NORMAL']
        prior=aim(old,mid,name)
        target=prior if name=='blink' else goal(mid,cfg,name)
        points[name]=target.tolist()
        p=channel(doc,buf,ip).copy()
        n=channel(doc,buf,inorm).copy()
        for ids,c,r,pole in centers:
            x=pos[ids].copy()
            v=normal[ids].copy()
            if name!='rest':
                x+=p[ids].astype(float)*1000.
                v+=n[ids]
            direction=(prior-c)/np.linalg.norm(prior-c)
            require(np.linalg.norm(x[pole[ids]].mean(0)-c-direction*(r+.73))<.0004,
                    'Changed gaze source '+name)
            delta=orbit(c,target)*orbit(c,prior).inv()
            world=(delta.apply(x-c)+c+origin)*.001
            shade=delta.apply(v)
            if name!='rest':
                world-=new[attr['POSITION']][ids]
                shade-=new[attr['NORMAL']][ids]
            p[ids],n[ids]=world,shade
        require(np.isfinite(p).all() and np.isfinite(n).all(),'Nonfinite eyes')
        new[ip],new[inorm]=p,n
    out=repack(doc,buf,new)
    stats=dict(controls=cfg,targets_mm=points)
    stats.update(measure(out,k,stats))
    require(stats['max_endpoint_error_mm']<.025,'Fixation drift')
    return out,stats


def optics(blob,k,config=None):
    require(k in ('f1','m1'),'Unknown actor')
    cfg=read_json(CONFIG)[k]['optics'] if config is None else config
    original=read_json(BASE)[k]
    require(isinstance(cfg,dict) and set(cfg)==set(original)-{'seed'},'Unexpected V2 controls')
    before=optical_tile(dict(original,**read_json(LAST)[k]))
    after=optical_tile(dict(original,**cfg))
    doc,data=parse(blob)
    require(doc['nodes'][0]['name']==k and doc['materials'][0]['extras']['age_cornea_v2'] is True,
            'Expected V2 optics')
    orm=read_texture(doc,data,0)
    x,y,r,b=BOX
    band=orm[y:b,x:r]
    require(np.array_equal(band,before),'Expected V15.6 optics')
    band[:]=after
    out=repack(doc,texture(doc,data,0,orm),{})
    return out,dict(controls=cfg,changed=int((before!=after).any(2).sum()),box=list(BOX))

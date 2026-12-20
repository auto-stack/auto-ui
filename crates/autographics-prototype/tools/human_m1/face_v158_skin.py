"""Spatial pigmentation, fine follicle pattern and roughness on the registered dermis."""
from pathlib import Path

import numpy as np
from scipy.ndimage import gaussian_filter as blur

from face_v6_model import surface_component
from face_v11_skin import X0,Y0,H,W,local_chart,read_texture,texture,noise
from face_v12_projection import mesh,ROWS
from mv_measure import read_json
from nose_v5_mesh import parse,repack,channel
from surface import smooth
from verify import require

SPEC=Path(__file__).with_suffix('.at')
GAINS=('pigment','pores','vellus','gloss','warmth')


def check(cfg):
    require(isinstance(cfg,dict) and set(cfg)=={'seed',*GAINS} and type(cfg['seed']) is int
            and 0<=cfg['seed']<2**32 and all(type(cfg[n]) in (float,int) and 0<=cfg[n]<=1. for n in GAINS),
            'Unknown dermis parameters')


def pattern(chart,ey,mouth,cfg):
    check(cfg)
    xyz,valid=chart
    x,y,z=xyz.transpose(2,0,1)
    a=abs(x)
    def patch(cx,cy,w,h):
        return np.exp(-((a-cx)/w)**2-((y-cy)/h)**2)
    w=valid*smooth(68.,50.,a)*smooth(-66.,-41.,z)*smooth(100.,76.,y)*smooth(-72.,-44.,y)
    w*=1.-smooth(36.,25.,a)*smooth(16.,10.,abs(y-mouth))
    w*=1.-smooth(23.,15.,abs(a-31.))*smooth(12.,5.3,abs(y-ey))
    w*=1.-smooth(21.,14.,a)*smooth(0.,-7.,y)
    rng=np.random.default_rng(cfg['seed'])
    cloud=noise(rng,x.shape,6.1)
    medium=noise(rng,x.shape,1.32)
    fine=noise(rng,x.shape,.47)
    follicles=blur((rng.random(x.shape)<.115)*rng.random(x.shape),(.53,.4))
    pore=blur((rng.random(x.shape)<.068)*rng.uniform(.3,1.,x.shape),.51)
    pore-=blur(pore,1.8)
    cheek=patch(36,ey-25,23,18)
    forehead=patch(10,ey+28,33,18)
    bridge=patch(3,ey-16,10,22)
    infra=patch(30,ey-10,18,6.1)
    jaw=smooth(mouth+9.,mouth-21.,y-.12*a)
    upper=patch(12,mouth+9,9,5.)
    # Pigment is in chart space. No direction, glint or camera is encoded.
    blush=cfg['warmth']*(.76*cheek+.6*patch(12,4,9,8)+.93*infra)
    chroma=cfg['pigment']*(cloud*2.8+medium*2.7)
    relief=cfg['pores']*(.8*medium+2.6*fine-25.*pore)*(1.+.36*cheek)
    beard=cfg['vellus']*(78.*follicles+6.)*(jaw+.67*upper)
    tint=(relief[...,None]+chroma[...,None]*[.38,.91,1.12]+blush[...,None]*[1.5,-5.0,-4.]
          -beard[...,None]*[1.1,1.,.8])
    oil=cfg['gloss']*(-31.*bridge-18.*forehead-8.*cheek+medium*9.+cloud*4.+pore*75.)
    return w,tint,oil


def bake(blob,k,config=None):
    cfg=read_json(SPEC)[k] if config is None else config
    doc,data=parse(blob)
    require(doc['materials'][0]['extras']['age_dermis_v1'],'Unregistered skin')
    attr=doc['meshes'][0]['primitives'][0]['attributes']
    p,f=mesh(blob,k)
    skin=surface_component(p,f,520)[0]
    uv=channel(doc,data,attr['TEXCOORD_0']).astype(float)
    w,color,rough=pattern(local_chart(p,skin,uv),p[ROWS['outer_r'],1],p[ROWS['seam'],1],cfg)
    alb,orm=[read_texture(doc,data,i) for i in (2,0)]
    slot=orm[Y0//2:(Y0+H)//2,X0//2:(X0+W)//2]
    yy,xx=np.indices(slot.shape[:2])
    protected=((xx+X0//2>=913)&(xx+X0//2<=953)&(yy+Y0//2>=493)&(yy+Y0//2<=565))|(slot[...,3]==0)
    w*=np.repeat(np.repeat(~protected,2,0),2,1)
    layer=alb[Y0:Y0+H,X0:X0+W,:3]
    old=layer.copy()
    layer[:]=np.rint(old+color*w[...,None]).clip(0,255)
    before=slot.copy()
    delta=(w*rough).reshape(H//2,2,W//2,2).mean((1,3))
    mask=(~protected)&(abs(delta)>.01)
    slot[...,1][mask]=np.rint(before[...,1][mask]+delta[mask]).clip(80,244)
    require(np.array_equal(before[protected],slot[protected]) and
            np.array_equal(before[...,[0,2,3]],slot[...,[0,2,3]]),'Changed contact or scattering mask')
    result=repack(doc,texture(doc,texture(doc,data,2,alb),0,orm),{})
    return result,dict(controls=cfg,albedo=int(np.any(layer!=old,axis=2).sum()),roughness=int(mask.sum()))

"""V12 scalp-bound guide patches, grouped locks and wrapped bun, in local mm.

Both tiers sample the same curves and use the V11 anisotropic hair island.
Changing one region's density must not reseed the next. The edges of each
sheet are tucked into the scalp or covered by neighbouring shorter hair.
"""
import json
from pathlib import Path

import numpy as np
from scipy.interpolate import CubicSpline, PchipInterpolator
from scipy.ndimage import gaussian_filter1d

from face_v11_hair import Layers,Scalp as V11Scalp,chart,check,normal,quads,tile,unit,P
from nose_v5_mesh import parse,channel,repack
from nose_views import CENTRES
from surface import smooth
from verify import require

SPEC=Path(__file__).with_suffix('.at')


class Scalp(V11Scalp):
    def __init__(self,p,actor,c):
        super().__init__(p,actor,c)
        # Smooth ear notch. The lowest tips are free strands, unconnected
        # to the lining. Each temple has a slightly different growth line.
        self.line=PchipInterpolator(
            [0.,.18,.36,.58,.78,.92,1.04,1.14,1.225,1.31,1.48,1.66,1.84,2.04,2.28,2.58,P],
            [1.12,1.096,1.073,1.08,1.14,1.22,1.33,1.47,1.567,1.558,1.47,1.50,1.665,1.921,2.064,2.175,2.218])

    def hairline(self,a):
        x=np.abs(a)
        front=smooth(1.24,.50,x)
        width=.004*np.cos(23.*a)+.006*np.sin(31.*a)+.002*np.cos(71.*a)
        shape=(.018 if self.female else -.025)*front+.018*np.sin(3.*a)
        return self.line(x)+shape+width-self.c['hairline_mm']*.011

    def depth(self,d):
        x,y,z=np.moveaxis(d,-1,0)
        top=smooth(.0,.86,y)
        front=smooth(.04,.8,z)
        if self.female:
            bulk=3.3+4.5*top+.8*front+3.1*smooth(-.06,-.90,z)
        else:
            bulk=1.9+6.4*top+2.1*front
        part=self.c['part']*(.72+.28*z)+.012*np.sin(11.*y)
        divide=1.-.48*np.exp(-((x-part)/.069)**2)*smooth(-.36,.18,z)
        ramp=smooth(.15,15.,self.margin(d))
        return self.c['volume']*bulk*ramp*divide-.47*(1.-ramp)


def seed(h,sign,zone):
    h.rng=np.random.default_rng([h.s.c['seed'],int(sign>0),zone])
    return h.rng


def brush(h,rays,height,dye,name,waves,amount,fall):
    """One shared undercoat with variable-width ridges and softer raised locks."""
    count,steps=rays.shape[:2]
    u=np.linspace(0.,1.,count)[:,None]
    t=np.linspace(0.,1.,steps)[None,:]
    # Groups split and merge as their path changes direction. Break up the
    # common panel end before draping separated, independently tapered tips.
    phase=2.*P*(u*waves+.13*np.cos(21.*u+4.*t)+.09*np.sin(6.*t-8.*u))
    groups=(.72*np.sin(phase)+.37*np.sin(2.17*phase+1.)+.23*np.sin(3.23*phase-2.*t))
    height=height+amount*groups*np.sin(P*t)**.69*(1.-.46*smooth(.55,.92,t))
    height-=fall*smooth(.75+.045*np.sin(phase),1.,t)
    q=h.s.surface(rays,height)
    p=gaussian_filter1d(q,.57,axis=1,mode='nearest')
    du=np.gradient(p,axis=0)
    n=unit(np.cross(du,np.gradient(p,axis=1)))
    n[(n*rays).sum(-1)<0.]*=-1.
    n=unit(.55*n+.45*rays)
    v=(1.+.26*groups+.12*np.cos(97.*u+1.8*t))*dye
    width=9 if h.full else 6
    x=1.-abs(np.arange(count)[:,None]%(2*width)-width)/width
    uv=chart(.13+.76*x,.12+.78*t)
    idx=np.arange(count*steps).reshape(count,steps)
    h.part(p.reshape(-1,3),quads(idx),n.reshape(-1,3),v,uv.reshape(-1,2),name)
    r=h.rng
    # Half-tapered ribbons share an anchor with their finer companion hairs.
    locks=waves*(3 if h.full else 2)
    picks=np.clip(np.round(np.linspace(0,count-1,locks)+r.normal(0.,.78,locks)).astype(int),1,count-2)
    side=unit(np.cross(np.gradient(p[picks],axis=1),rays[picks]))
    sway=r.uniform(-3.1,3.1,(locks,1))*np.sin(t*P)+r.uniform(-2.8,2.8,(locks,1))*np.sin(2.*P*t)
    lift=r.uniform(.33,2.33,(locks,1))*np.sin(P*t)**.81-3.63*smooth(.19,0.,t)
    lift-=r.uniform(-.35,2.9,(locks,1))*smooth(.68,1.,t)
    base=p[picks]+rays[picks]*lift[...,None]+side*sway[...,None]
    width=r.uniform(.42,1.55,(locks,1))*(.06+np.sin(P*t)**.8)
    h.ribbon(base,rays[picks],width,width*.23,r.uniform(.63,1.45,(locks,1)),name+'_locks')
    m=locks*(2 if h.full else 1)
    ids=np.arange(m)%locks
    spread=r.uniform(-2.,2.,(m,1))+.8*np.sin(t*7.+r.uniform(-P,P,(m,1)))
    arc=r.uniform(.42,2.51,(m,1))*np.sin(P*t)**.74-1.8*smooth(.28,.0,t)
    q=base[ids]+rays[picks[ids]]*arc[...,None]+side[ids]*spread[...,None]
    fine=r.uniform(.084,.21,(m,1))*(.12+np.sin(P*t)**.7)
    h.ribbon(q,rays[picks[ids]],fine,0.,r.uniform(.6,2.6,(m,1)),name+'_filaments',2)
    return p


def over(h,sign):
    """Root to temple and crown, with a lightly offset, broken parting."""
    s=h.s
    f=s.female
    seed(h,sign,1)
    u=np.linspace(0.,1.,114 if h.full else 64)
    c=s.c['part']
    # Keep the first row close to the forehead. Stagger the two sides along
    # the same curved divide, then comb the near roots up and back.
    angle=1.112-1.58*u+(.058 if f else .041)*smooth(.23,.0,u)
    x=c*(.72+.28*np.sin(angle))+.012*np.sin(11.*np.cos(angle))
    x+=sign*(-.011+.009*np.sin(72.*u)+.005*np.cos(111.*u)-.013*smooth(.12,.0,u))
    root=unit(np.stack([x,np.cos(angle),np.sin(angle)],-1))
    if f:
        via=[root,unit(root+[.23*sign,.105,.085]),
             normal(sign*(.60+.30*u),1.078-1.00*u+.25*u**3),
             normal(sign*(1.01+.42*u),1.28-1.*u+.15*u**3),
             normal(sign*(1.37+.29*u),1.46-1.13*u+.20*u**3),
             normal(sign*(1.91+.22*u),1.385-.80*u+.10*u**3),
             normal(sign*(2.53+.15*u),1.15-.47*u),normal(sign*(3.11-.04*u),1.012-.33*u)]
        knots=[0.,.09,.21,.33,.46,.61,.83,1.]
    else:
        long=sign<0
        via=[root,unit(root+[.27*sign,.16,.125]),
             normal(sign*((.29 if long else .69)+.91*u),1.053-.93*u+.09*u*u),
             normal(sign*((.80 if long else 1.)+.92*u),1.193-.82*u+.128*u*u),
             normal(sign*(1.24+1.50*u),1.43-.52*u+.24*u*u),
             normal(sign*(1.493+1.57*u),1.527+.63*smooth(.18,.87,u))]
        knots=[0.,.13,.32,.52,.73,1.]
    t=np.linspace(0.,1.,38 if h.full else 22)
    d=unit(CubicSpline(knots,np.stack(via,axis=1),axis=1)(t))
    t=t[None,:]
    u=u[:,None]
    near=smooth(.57,.0,u)
    crest=np.exp(-((t-(.27 if f else .425))/.218)**2)*smooth(0.,.22,t)
    step=(.145 if sign>0. else .158) if f else (.088 if sign>0. else .112)
    i=np.arccos(d[:,:,1])+near*step*crest+.026*near*np.sin(14.*t+sign*1.6)*np.sin(P*t)
    d=normal(np.arctan2(d[:,:,0],d[:,:,2]),i)
    amp=(2.45 if f else 3.1)+1.47*np.sin(u*15.+3.*t)+.81*np.cos(33.*u+7.*t)
    height=amp*np.sin(P*t)**.72+1.07
    if f:
        height+=3.2*np.exp(-((t-.16)/.146)**2)
    else:
        height+=(8.8 if sign<0 else 5.3)*np.exp(-((t-.28)/.22)**2)*smooth(.62,.04,u)
    height-=1.1*smooth(.079,.0,t)+1.65*smooth(.07,.0,u)+3.9*smooth(.78,1.,u)
    height+=2.79*smooth(.16,.0,t)*smooth(.25,.0,u)
    if not f:
        height+=2.6*smooth(.28,.06,u)*np.exp(-((t-.44)/.26)**2)
        height+=1.77*smooth(.65,.87,t)*smooth(.11,.49,u)
        # Sink the outer sheet before it reaches the ear. The finer
        # tapered tips are left to define the visible edge.
        a=np.abs(np.arctan2(d[:,:,0],d[:,:,2]))
        height-=5.8*smooth(1.22,1.48,a)*smooth(2.08,1.65,a)*smooth(1.26,1.48,i)
    value=.43+.65*smooth(.0,.15,t)-.19*smooth(.70,1.,t)
    p=brush(h,d,height,value,'comb',10,1.48,6.3)
    broken_roots(h,p,d,sign)
    forelock(h,p,d,sign)
    fine_roots(h,p,d,sign)


def broken_roots(h,p,d,sign):
    r=seed(h,sign,2)
    m=117 if h.full else 44
    k=int(d.shape[1]*.35)
    t=np.linspace(0.,1.,k)[None,:]
    pick=r.integers(0,2*len(d)//3,m)
    pick[:m//3]=r.integers(0,7,m//3)
    g=d[pick,:k]
    q=p[pick,:k].copy()
    rise=r.uniform(.0,2.12,(m,1))*np.sin(P*t)-4.3*smooth(.37,.0,t)-2.2*smooth(.65,1.,t)
    q+=g*rise[...,None]
    q[:,:,0]-=sign*r.uniform(-.75,6.83,(m,1))*(1.-t)**1.4
    q[:,:,1]+=r.uniform(-2.1,3.12,(m,1))*np.sin(P*t)
    q-=g*(2.6*smooth(.61,.03,t)*smooth(.04,.12,pick[:,None]/len(d)))[...,None]
    q+=g*(.72*np.sin(P*t)*smooth(.0,.08,pick[:,None]/len(d)))[...,None]
    w=r.uniform(.07,.181,(m,1))*(.15+np.sin(P*t)**.6)
    h.ribbon(q,g,w,.11*w,r.uniform(.65,2.6,(m,1)),'parting',2)


def forelock(h,p,d,sign):
    """Grouped low arcs across the brow. Keep the roots inside the main wave."""
    r=seed(h,sign,3)
    f=h.s.female
    k=int(d.shape[1]*(.61 if f else .82))
    t=np.linspace(0.,1.,k)[None,:]
    m=16
    pick=r.integers(0,6,m)
    pick[::3]=0
    phase=r.uniform(-P,P,(m,1))
    fall=r.uniform(.22,8.2 if f else 6.3,(m,1))*np.sin(P*t)**.76
    fall+=r.uniform(-3.8,5.6,(m,1))*np.sin(2.*P*t)+np.sin(3.*P*t+phase)*np.sin(P*t)*1.85
    rise=r.uniform(1.7,4.46,(m,1))*np.sin(P*t)**.65-3.8*smooth(.21,0.,t)-3.65*smooth(.73,1.,t)
    axis=d[pick,:k]
    q=p[pick,:k]+axis*rise[...,None]
    q[:,:,1]-=fall
    q=gaussian_filter1d(q,.63,axis=1,mode='nearest')
    width=r.uniform(.14,.49 if f else .34,(m,1))*(.05+np.sin(P*t)**.7)
    h.ribbon(q,axis,width,.24*width,r.uniform(.64,1.5,(m,1)),'forelock')
    count=m*(5 if h.full else 2)
    parent=np.arange(count)%m
    v=axis[parent]
    loose=q[parent]+v*(r.uniform(.12,1.76,(count,1))*np.sin(P*t))[...,None]
    loose[:,:,1]+=r.uniform(-3.45,3.45,(count,1))*np.sin(P*t)+.79*np.sin(9.*t+phase[parent])
    w=r.uniform(.055,.197,(count,1))*(.09+np.sin(P*t)**.66)
    h.ribbon(loose,v,w,0.,r.uniform(.58,2.71,(count,1)),'flyaway',2)

def fine_roots(h,p,d,sign):
    """Narrow root arcs cross the leading edge and settle into the wave."""
    r=seed(h,sign,8)
    m=173 if h.full else 64
    t=np.linspace(.0,1.,11 if h.full else 7)[None,:]
    start=r.uniform(.0,.41 if h.s.female else .57,(m,1))
    start[:m//6]*=.13
    along=start+r.uniform(.081,.213,(m,1))*t
    knots=np.linspace(0.,1.,p.shape[1])
    q=CubicSpline(knots,p[0])(along)
    axis=unit(CubicSpline(knots,d[0])(along))
    drift=(r.uniform(.43,6.2,(m,1))*(1.-t)**1.12+
           r.uniform(-1.,2.,(m,1))*np.sin(P*t)+.56*np.sin(47.*along))
    rise=-3.1*(1.-t)**5+r.uniform(.52,2.6,(m,1))*np.sin(P*t)-1.7*t**3
    q+=axis*rise[...,None]
    q[:,:,1]-=drift*(1.-.51*smooth(.39,.61,along))
    q[:,:,0]-=sign*r.uniform(.06,6.2,(m,1))*smooth(.13,.0,along)*(1.-t)
    width=r.uniform(.067,.188,(m,1))*(.15+np.sin(P*t)**.68)
    h.ribbon(q,axis,width,0.,r.uniform(.8,2.54,(m,1)),'wisps',2)


def crown(h):
    """Guide over the exposed posterior pole, joining both halves at the tie."""
    seed(h,1.,9)
    n=51 if h.full else 32
    u=np.linspace(0.,1.,n)[:,None]
    t=np.linspace(0.,1.,18 if h.full else 12)[None,:]
    d=normal(1.89+2.51*u+.09*np.sin(t*P),.046+1.36*t)
    off=2.0+.86*np.sin(t*P)-4.1*smooth(.25,0.,t)
    off=off-3.7*smooth(.27,.0,u)-3.7*smooth(.73,1.,u)
    brush(h,d,off,.63+.21*np.sin(t*P),'crown',5,.69,4.3)


def flanks(h,sign):
    seed(h,sign,4)
    s=h.s
    u=np.linspace(0.,1.,81 if h.full else 47)[:,None]
    t=np.linspace(0.,1.,22 if h.full else 12)[None,:]
    a0=.76+(P-.76)*u
    i0=s.hairline(sign*np.minimum(a0,P))
    if s.female:
        a=a0+(P-a0)*(.53*t+.47*t**1.75)
        i=i0*(1.-t)+.97*t-.065*np.sin(P*t)
        i=np.minimum(i,s.hairline(sign*np.minimum(a,P)))
    else:
        a=a0-(P-a0)*.085*np.sin(.65*t*P)*smooth(1.4,2.01,a0)
        i=i0-t*(.83+.61*u)
    rays=normal(sign*a,i)
    height=1.15*np.sin(P*t)**.7-.19-1.48*smooth(.19,0.,t)
    height=height+np.sin(P*t)*(.66*np.sin(17.*u+4.*t)+.53*np.sin(28.*u-3.*t))
    if not s.female:
        height-=.88*smooth(.23,.63,t)
    value=.52+.35*smooth(0.,.34,t)
    brush(h,rays,height,value,'temple',10,.84,3.3)


def edge(h,sign):
    """Scattered follicles in front, denser, slightly longer ones at the ear."""
    s=h.s
    r=seed(h,sign,5)
    count=322 if h.full else 128
    a=r.uniform(.0,P,(count,1))
    a[:count//2]=r.uniform(.0,1.52,(count//2,1))
    t=np.linspace(0.,1.,10 if h.full else 7)[None,:]
    tip=s.hairline(sign*a)+r.uniform(-.038,.034,(count,1))-.047*smooth(1.44,1.75,a)
    az=a+np.minimum(P-a,r.uniform(.04,.28,(count,1))*smooth(2.52,1.27,a))*t
    tilt=tip-r.uniform(.088,.28,(count,1))*t+.027*np.sin(P*t)*np.sin(36.*a)
    d=normal(sign*az,tilt)
    up=r.uniform(.8,2.75,(count,1))*np.sin(P*t)**.66-.73*t-.11
    q=s.surface(d,up)
    width=r.uniform(.06,.187,(count,1))*(.085+np.sin(P*t)**.62)
    h.ribbon(q,d,width,0.,r.uniform(.87,2.2,(count,1)),'roots',2)


def sideburn(h,sign):
    """Soft short sideburns follow the skin curvature, narrowing toward the ear."""
    r=seed(h,sign,6)
    s=h.s
    f=s.female
    m=57 if h.full else 29
    t=np.linspace(0.,1.,15 if h.full else 9)[None,:]
    u=r.uniform(.0,1.,(m,1))
    curl=(.057 if f else .022)*np.sin(2.*P*t-.7)
    a=1.214+.145*(1.-t)+(.27-.071*t)*(u-.5)-curl*t
    a+=r.uniform(-.036,.036,(m,1))*np.sin(P*t)
    i=1.239+(.61 if f else .421)*t
    i=i+t*(.077*np.sin(P*u)+r.uniform(-.103,.158 if f else .027,(m,1)))
    if f:
        a-=.072*np.sin(1.64*P*t)*t+.126*t*u
        a+=r.normal(0.,.049,(m,1))*t
    d=normal(sign*a,i)
    lift=r.uniform(1.2,5.1 if f else 1.9,(m,1))*np.sin(P*t)-2.8*smooth(.42,0.,t)
    q=s.surface(d,lift+(2.26 if f else .87)*t)
    width=r.uniform(.095,.31 if f else .48,(m,1))*(.11+1.-t**1.8)
    h.ribbon(q,d,width,.18*width,r.uniform(.66,1.5,(m,1)),'sideburn',2)


def knot(h):
    """Oblique coiled bun. Helical rolls converge on the recessed central tie."""
    s=h.s
    size=s.c['bun_mm']
    if not size:
        return
    seed(h,1.,7)
    axis=unit(np.array([.09,.63,-.82]))
    center=s.center+axis*(s.radius(axis[None])[0]+size*.49)
    count,steps=(85,28) if h.full else (51,18)
    u=np.linspace(0,2.*P,count)[:,None]
    t=np.linspace(.0008,.9992,steps)[None,:]
    spin=u+2.27*t+.48*np.sin(P*t)
    phase=8.*u+.92*np.sin(6.*t+u)
    rise=(1.4*np.cos(phase)+.51*np.sin(phase*2.+1.))*np.sin(P*t)**.7
    angle=t*P
    radial=np.sin(angle)**.82
    x=np.cos(angle)*(1.-.34*np.exp(-(radial/.32)**2))
    d=unit(np.stack(np.broadcast_arrays(np.cos(angle),np.cos(spin)*radial,-np.sin(spin)*radial),-1))
    q=np.stack(np.broadcast_arrays(x,np.cos(spin)*radial,-np.sin(spin)*radial),-1)
    q*=np.array([1.14,.96,1.01])
    p=center+q*(size+rise)[...,None]
    n=unit(np.cross(np.gradient(p,axis=0),np.gradient(p,axis=1)))
    n[(n*d).sum(-1)<0.]*=-1.
    uv=chart(.13+.74*(1.-abs(np.arange(count)[:,None]%16-8)/8),.12+.75*t)
    idx=np.arange(p.size//3).reshape(-1,steps)
    value=(.79+.27*np.cos(phase))*(.24+.76*smooth(.0,.43,radial))
    h.part(p.reshape(-1,3),quads(idx),n.reshape(-1,3),value,uv.reshape(-1,2),'knot')
    r=h.rng
    m=78 if h.full else 26
    pick=r.integers(1,count-1,m)
    lift=r.uniform(.31,2.98,(m,1))*np.sin(P*t)**.61-.6
    q=p[pick]+d[pick]*lift[...,None]
    q+=np.gradient(p,axis=0)[pick]*np.sin(7.*t+r.uniform(0.,P*2.,(m,1)))[...,None]
    width=r.uniform(.07,.29,(m,1))*(.09+np.sin(t*P)**.7)
    h.ribbon(q,d[pick],width,0.,r.uniform(.8,2.3,(m,1)),'coil',2)


def groom(p,actor,config,level):
    h=Layers(Scalp(p,actor,config),level)
    h.lining()
    for sign in (-1.,1.):
        flanks(h,sign)
        over(h,sign)
        edge(h,sign)
        sideburn(h,sign)
    crown(h)
    knot(h)
    return h


def bake(blob:bytes,actor:str,*,level='full',config=None):
    """Append the groom without changing base geometry, skinning or animated rows."""
    require(actor in ('f1','m1') and level in ('full','medium'),'Unknown actor or hair level')
    cfg=config if config is not None else json.loads(SPEC.read_text(encoding='utf8'))[actor]
    check(cfg)
    doc,buf=parse(blob)
    mesh,=doc['meshes']
    prim,=mesh['primitives']
    require(doc['nodes'][0]['name']==actor,'Actor mismatch')
    a=prim['attributes']
    require(set(a)=={'POSITION','NORMAL','COLOR_0','TEXCOORD_0','JOINTS_0','WEIGHTS_0'},'Invalid attributes')
    read=lambda idx:channel(doc,buf,idx)
    origin=np.array(CENTRES[actor])*1000.
    p=read(a['POSITION']).astype(float)*1000.-origin
    require(np.all(read(a['JOINTS_0'])==[0,1,0,0]),'Unregistered head rig')
    prior=read(prim['indices']).reshape(-1,3)
    h=groom(p,actor,cfg,level)
    q,f,n,color,uv=h.finish()
    def insert(key,values):
        i=a[key]
        old=read(i)
        streams[i]=np.vstack([old,values.astype(old.dtype)])
    streams={}
    insert('POSITION',(q+origin)*.001)
    insert('NORMAL',n)
    insert('COLOR_0',color)
    insert('TEXCOORD_0',uv)
    insert('JOINTS_0',np.tile([0,1,0,0],(len(q),1)))
    insert('WEIGHTS_0',np.tile([0.,1.,0.,0.],(len(q),1)))
    streams[prim['indices']]=np.vstack([prior,f+len(p)]).reshape(-1,1).astype('<u4')
    for target in prim.get('targets',()):
        for index in target.values():
            old=read(index)
            streams[index]=np.vstack([old,np.zeros((len(q),old.shape[1]),old.dtype)])
    buf=tile(doc,buf,read(a['TEXCOORD_0']),prior)
    doc['asset']['copyright']+=' AGE procedural hair V12.'
    stats=dict(version=12,level=level,config=cfg,vertices=len(q),triangles=len(f),groups=h.counts,
               max_y_mm=float(q[:,1].max()),min_y_mm=float(q[:,1].min()))
    return repack(doc,buf,streams),stats

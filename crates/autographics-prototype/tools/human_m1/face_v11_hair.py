"""Procedural V11 scalp, continuous parted guide fields, root fibres and tendrils.

Distances are measured in the registered head's local millimetres. No raster
photographs or external meshes enter the bake. The 2K/1K atlas pair is shared
between both detail levels and all source surface rows remain addressable.
"""
from io import BytesIO
import json
from pathlib import Path

import numpy as np
from PIL import Image
from scipy.interpolate import CubicSpline, PchipInterpolator
from scipy.ndimage import gaussian_filter, gaussian_filter1d, map_coordinates

from face_v10_hair import Scalp as BaseScalp,Layers as BaseLayers,unit,normal,quads,check,TILE,P
from nose_portrait import png
from nose_v5_mesh import parse,channel,repack
from nose_views import CENTRES
from surface import smooth
from verify import require

SPEC=Path(__file__).with_suffix('.at')


class Scalp(BaseScalp):
    """Soft transition from the cut edge around the ears to the nape."""
    def __init__(self,p,actor,c):
        super().__init__(p,actor,c)
        self.line=PchipInterpolator(
            [0.,.19,.41,.59,.81,1.,1.10,1.18,1.245,1.30,1.38,1.58,1.73,1.88,2.,2.20,2.55,P],
            [1.12,1.094,1.09,1.126,1.18,1.31,1.39,1.53,1.71,1.67,1.56,1.52,1.57,1.74,1.93,2.065,2.22,2.26])

    def hairline(self,a):
        x=abs(a)
        width=.009*np.cos(21.*a)+.004*np.sin(49.*a)+.003*np.cos(103.*a)
        shape=(.011 if self.female else -.014)*smooth(1.1,.7,x)+.016*np.sin(3.*a)
        return self.line(x)+shape+width-self.c['hairline_mm']*.011

    def margin(self,d):
        a=np.arctan2(d[...,0],d[...,2])
        return (self.hairline(a)-np.arccos(d[...,1].clip(-1.,1.)))*90.

    def depth(self,d):
        x,y,z=np.moveaxis(d,-1,0)
        top=smooth(.0,.86,y)
        front=smooth(.04,.8,z)
        if self.female:
            bulk=3.7+4.1*top+1.0*front+3.*smooth(-.06,-.90,z)
        else:
            bulk=2.2+7.*top+2.1*front
        part=self.c['part']*(.84+.19*z)
        divide=1.-.67*np.exp(-((x-part)/.058)**2)*smooth(-.36,.18,z)
        ramp=smooth(-.2,16.,self.margin(d))
        return self.c['volume']*bulk*ramp*divide-.53*(1.-ramp)


def chart(s,t):
    u,v=np.broadcast_arrays(s,t)
    return np.stack([32.+144.*u,980.+512.*v],-1)/2048.


class Layers(BaseLayers):
    def sheet(self,p,f,n,dye,name):
        self.part(p,f,n,dye,np.tile(chart(.045,.02),(len(p),1)),name)

    def ribbon(self,tracks,guides,width,relief,dye,name,cols=3):
        """Conic tips. Align tangent with the long axis of each fibre."""
        count,length=tracks.shape[:2]
        tang=unit(np.gradient(tracks,axis=1))
        side=unit(np.cross(tang,guides))
        n=unit(np.cross(side,tang))
        across=np.linspace(-1.,1.,cols)[None,None,:]
        w=np.broadcast_to(width,(count,length))[:,:,None]
        b=np.broadcast_to(relief,(count,length))[:,:,None]
        p=tracks[:,:,None,:]+side[:,:,None,:]*(w*across)[...,None]+n[:,:,None,:]*(b*(1.-across**2))[...,None]
        ns=unit(n[:,:,None,:]+side[:,:,None,:]*(across*np.minimum(.26,b/(w+.08)))[...,None])
        value=np.broadcast_to(dye,(count,length))[:,:,None]*(1.-.32*across**2)
        r=self.rng
        bias=r.uniform(.35,.65,(count,1,1))
        t=np.linspace(0.,1.,length)[None,:,None]
        spread=r.uniform(.10,.25,(count,1,1))
        uv=chart(bias+spread*across,r.uniform(.12,.25,(count,1,1))+.65*t)
        idx=np.arange(p.size//3).reshape(p.shape[:-1])
        self.part(p.reshape(-1,3),quads(idx),ns.reshape(-1,3),value,uv.reshape(-1,2),name)

    def stream(self,rays,offset,dye,name,osc=9):
        # A whole panel is one surface. Local normals follow the head and the
        # projected comb field, preserving tangents through patch boundaries.
        nt,nv=rays.shape[:2]
        u=np.linspace(0.,1.,nt)[:,None]
        t=np.linspace(0.,1.,nv)[None,:]
        r=self.rng
        phase=2.*P*(u*osc+.11*np.sin(7.*u+6.*t)+.04*np.cos(26.*u+3.*t))
        ramp=smooth(.0,.21,t)*smooth(1.,.74,t)
        wave=np.sin(phase)+.36*np.sin(phase*2.45+.071)+.19*np.sin(phase*3.75-1.)
        rise=offset+wave*.94*ramp
        p=self.s.surface(rays,rise)
        p=gaussian_filter1d(p,.68,axis=1,mode='nearest')
        du=np.gradient(p,axis=0)
        dv=np.gradient(p,axis=1)
        shape=unit(np.cross(du,dv))
        flip=np.sum(shape*rays,axis=2)<0.
        shape[flip]*=-1.
        n=unit(.64*shape+.36*rays)
        contrast=r.uniform(.85,1.12,(nt,1))
        value=dye*(1.+.21*wave)*contrast
        # Repeat transverse fibres with a triangle-wave fold. Each tile
        # boundary is a whole geometric row to prevent texture discontinuities.
        width=10 if self.full else 8
        x=1.-abs(np.arange(nt)[:,None]%(2*width)-width)/width
        uv=chart(.13+.76*x,.12+.78*t)
        idx=np.arange(nt*nv).reshape(nt,nv)
        self.part(p.reshape(-1,3),quads(idx),n.reshape(-1,3),value,uv.reshape(-1,2),name)
        # Stagger root and tip locations. These fibres can rise above the
        # darker comb surface to expose a soft, broken silhouette.
        picks=r.integers(1,nt-1,int(nt*(1.17 if self.full else .55)))
        m=len(picks)
        phase=r.uniform(-P,P,(m,1))
        tangle=r.uniform(-.45,.45,(m,1))+.73*np.sin(t*9.+phase)
        lift=r.uniform(.26,1.9,(m,1))*np.sin(t*P)**.66-.94*smooth(.14,0.,t)-1.6*smooth(.80,1.,t)
        base=p[picks]+du[picks]*tangle[...,None]+rays[picks]*lift[...,None]
        amount=.075+r.uniform(.05,.19,(m,1))*(1.-t)
        w=amount*(.10+np.sin(P*t)**.7)
        self.ribbon(base,rays[picks],w,0.,r.uniform(.45,2.75,(m,1)),name+'_filaments',2)


def sweep(h,sign):
    """Profile-spanning comb field, with a single, narrow bowed seam."""
    s=h.s
    f=s.female
    count=116 if h.full else 68
    u=np.linspace(0.,1.,count)
    c=s.c['part']
    # Carry the leading rows to the frontal hairline. Keep the crown and
    # nape anchors fixed as the roots turn into the central parting.
    root_angle=1.131-1.53*u+(.054 if f else .051)*smooth(.27,0.,u)
    center=c*(.96-.32*u)+.011*np.sin(14.*u)+.002*np.sin(73.*u)+.002*np.sin(124.*u)
    part=unit(np.stack([center-sign*.010,np.cos(root_angle),np.sin(root_angle)],axis=1))
    if f:
        route=[part,unit(part+[.26*sign,.08,.085]),
               normal(sign*(.64+.25*u),1.12-1.00*u+.24*u**3),
               normal(sign*(1.01+.42*u),1.34-1.0*u+.12*u**3),
               normal(sign*(1.41+.29*u),1.49-1.12*u+.17*u**3),
               normal(sign*(1.88+.22*u),1.39-.75*u+.08*u**3),
               normal(sign*(2.52+.12*u),1.17-.43*u),normal(sign*(3.11-.04*u),1.045-.28*u)]
        knots=[0.,.09,.21,.33,.46,.61,.83,1.]
    else:
        left=sign<0
        route=[part,unit(part+[.27*sign,.065,.14 if left else .10]),
               normal(sign*(.22 if left else .7)+sign*.94*u,1.17-.95*u+.06*u*u),
               normal(sign*((.74 if left else 1.)+.84*u),1.26-.81*u+.095*u*u),
               normal(sign*(1.15+u*1.31),1.48-.65*u+.12*u*u),
               normal(sign*(1.46+u*1.51),1.53-.44*u+.24*u*u)]
        knots=[0.,.15,.36,.59,.79,1.]
    t=np.linspace(0.,1.,40 if h.full else 23)
    d=unit(CubicSpline(knots,np.stack(route,axis=1),axis=1)(t))
    t=t[None,:]
    u=u[:,None]
    # Ordinal guide rows drape over the brow, then roll into the temples.
    # Their elevation changes continuously, with a single leading edge.
    near=smooth(.56,.0,u)
    step=(.18 if sign>0. else .166) if f else (.085 if sign>0. else .128)
    drop=np.exp(-((t-(.275 if f else .47))/.215)**2)
    drop*=smooth(.0,.22,t)
    i=np.arccos(d[:,:,1])+near*step*drop+.016*near*np.sin(15.*t+sign*1.5)*np.sin(P*t)
    d=normal(np.arctan2(d[:,:,0],d[:,:,2]),i)
    hill=np.sin(t*P)**.70
    height=(2.2 if f else 4.0)+1.1*np.sin(u*16.+3.*t)+.39*np.cos(31.*u+8.*t)
    lift=height*hill+1.2
    if not f:
        lift+=6.*np.exp(-((t-.30)/.21)**2)*smooth(.5,.03,u)
    else:
        lift+=2.*np.exp(-((t-.17)/.14)**2)
    lift-=1.*smooth(.062,0.,t)+.95*smooth(.07,0.,u)+2.2*smooth(.89,1.,u)+4.*smooth(.76,1.,t)
    lift+=near*drop*(1.75 if f else .66)
    lift+=(1.55 if f else 2.25)*smooth(.145,.0,t)*smooth(.31,.0,u)
    if not f:
        lift-=2.4*smooth(.86,1.,u)
    lift=gaussian_filter(lift,(1.,.77))
    dye=.58+.51*smooth(.0,.14,t)-.51*smooth(.74,1.,t)
    h.stream(d,lift,dye,'comb')
    fringe(h,d,lift)
    loose(h,d,lift)
    parting(h,d,lift,sign)
    wisps(h,d,lift,sign)


def wisps(h,d,rise,sign):
    """Short, irregular roots emerge from the first guide rows and fold back."""
    r=np.random.default_rng(h.s.c['seed']+(71 if sign>0 else 97))
    # Keep these seed streams separate so changes at the hairline do not
    # reshape the bun, nape, opposite temple or sideburns.
    saved=h.rng
    h.rng=r
    n=136 if h.full else 40
    steps=11 if h.full else 7
    u=np.linspace(0.,1.,steps)[None,:]
    start=r.uniform(.0,.30 if h.s.female else .47,(n,1))
    t=start+r.uniform(.045,.16,(n,1))*u
    knot=np.linspace(0.,1.,d.shape[1])
    base=h.s.surface(d[:3],rise[:3])
    centre=CubicSpline(knot,base[0])(t)
    tangent=unit(CubicSpline(knot,base[0]-base[2])(t))
    axis=unit(CubicSpline(knot,d[0])(t))
    part=smooth(.1,.01,t)
    wave=np.sin(P*u)
    offset=(r.uniform(.7,4.,(n,1))*(1.-u)**1.4+
            r.uniform(-.6,1.4,(n,1))*wave+.62*np.sin(65.*t)-2.8*u*u)
    lift=-2.35*(1.-u)**6+r.uniform(.48,2.3,(n,1))*wave-2.0*u**4
    q=centre+tangent*offset[...,None]+axis*lift[...,None]
    q[:,:,0]-=sign*part*(1.-u)*r.uniform(.05,2.4,(n,1))
    width=r.uniform(.044,.175,(n,1))*(.10+wave**.7)
    h.ribbon(q,axis,width,.16*width,r.uniform(.7,2.3,(n,1)),'wisps',2)
    h.rng=saved


def parting(h,d,rise,sign):
    """Cross the divide in slightly bowed strokes, feathering the exposed roots."""
    n=126 if h.full else 48
    r=h.rng
    k=int(d.shape[1]*.32)
    t=np.linspace(0.,1.,k)[None,:]
    pick=r.integers(1,len(d)//2,n)
    pick[:n//3]=r.integers(0,5,n//3)
    g=d[pick,:k]
    q=h.s.surface(g,rise[pick,:k])
    lift=r.uniform(.1,2.9,(n,1))*np.sin(P*t)-1.94*smooth(.0,.37,1.-t)-1.1*smooth(.25,0.,t)
    q+=g*lift[...,None]
    q[:,:,0]-=sign*r.uniform(-1.2,6.,(n,1))*(1.-t)**1.5
    q[:,:,1]-=r.uniform(-3.,6.,(n,1))*np.sin(P*t)
    width=r.uniform(.06,.25,(n,1))*(.06+np.sin(P*t)**.65)
    h.ribbon(q,g,width,0.,r.uniform(.52,2.5,(n,1)),'parting',2)


def loose(h,d,rise):
    """Separated flyaway hairs from crown to outer temples, including the part."""
    n=52 if h.full else 21
    r=h.rng
    total=d.shape[1]
    k=int(total*.56)
    t=np.linspace(0.,1.,k)[None,:]
    picks=r.integers(2,len(d)-3,n)
    src=h.s.surface(d[picks,:k],rise[picks,:k])
    axis=d[picks,:k]
    rot=unit(np.cross(np.gradient(src,axis=1),axis))
    side=r.uniform(-3.4,3.4,(n,1))*np.sin(t*P)
    lift=r.uniform(1.4,4.35,(n,1))*np.sin(t*P)
    lift-=2.9*smooth(.15,0.,t)+3.42*smooth(.72,1.,t)
    q=src+rot*side[...,None]+axis*lift[...,None]
    q=gaussian_filter1d(q,.37,axis=1)
    width=r.uniform(.06,.146,(n,1))*(.12+np.sin(t*P)**.63)
    h.ribbon(q,axis,width,0.,r.uniform(.72,1.8,(n,1)),'flyaway',2)


def flanks(h,sign):
    s=h.s
    count=77 if h.full else 45
    u=np.linspace(0.,1.,count)[:,None]
    t=np.linspace(0.,1.,21 if h.full else 12)[None,:]
    a0=.84+2.30*u
    i0=s.hairline(sign*a0)
    if s.female:
        a=a0+(P-a0)*(.5*t+.50*t**1.65)
        i=i0*(1.-t)+1.02*t-.08*np.sin(P*t)
        i=np.minimum(i,s.hairline(sign*a)+.012)
    else:
        a=a0+(P-a0)*.18*np.sin(t*P)
        i=i0-t*(.83+.41*u)
    d=normal(sign*a,i)
    lift=1.24*np.sin(t*P)**.7-.26-2.15*smooth(.67,1.,t)-2.4*smooth(.13,0.,t)
    lift=lift+np.sin(t*P)*(.73*np.sin(16.*u+4.*t)+.52*np.sin(32.*u-3.*t))
    h.stream(d,lift,.74+.19*np.sin(t*P),'temple',12)


def edge(h,sign):
    """Root filaments grow over the hairline and fan into the main locks."""
    s=h.s
    r=h.rng
    count=317 if h.full else 134
    a=r.uniform(.0,3.14,(count,1))
    a[:count//2]=r.uniform(.09,1.52,(count//2,1))
    i=s.hairline(sign*a)
    t=np.linspace(0.,1.,10 if h.full else 7)[None,:]
    reach=r.uniform(.045,.32,(count,1))
    tip=i+r.uniform(-.046,.027,(count,1))
    az=np.minimum(P,a+reach*t)
    inclination=tip-r.uniform(.10,.33,(count,1))*t
    d=normal(sign*az,inclination)
    lift=r.uniform(.9,2.4,(count,1))*np.sin(t*P)**.65-.82*t-.23
    p=s.surface(d,lift)
    width=r.uniform(.038,.118,(count,1))*(.035+np.sin(t*P)**.64)
    h.ribbon(p,d,width,0.,r.uniform(.9,2.,(count,1)),'roots',2)


def fringe(h,d,rise):
    """Wrap a fringe of tapered tendrils around the leading comb rows."""
    r=h.rng
    n=76 if h.full else 32
    k=int(d.shape[1]*(.58 if h.s.female else .86))
    t=np.linspace(0.,1.,k)[None,:]
    base=h.s.surface(d[:5,:k],rise[:5,:k])
    pick=r.integers(0,4,n)
    slope=unit(gaussian_filter1d(base[0]-base[2],1.6,axis=0))
    phase=r.uniform(-P,P,(n,1))
    offset=r.uniform(-.4,9.,(n,1))*np.sin(P*t)**.76
    offset+=r.uniform(-4.5,4.5,(n,1))*np.sin(2.*P*t)
    offset+=np.sin(4.*P*t+phase)*np.sin(P*t)*1.1
    lift=r.uniform(.3,4.25,(n,1))*np.sin(P*t)**.6-2.1*smooth(.14,.0,t)
    lift-=3.*smooth(.72,1.,t)
    q=base[pick]+slope*offset[...,None]+d[pick,:k]*lift[...,None]
    q=gaussian_filter1d(q,.72,axis=1,mode='nearest')
    w=r.uniform(.063,.24,(n,1))*(.1+np.sin(P*t)**.65)
    h.ribbon(q,d[pick,:k],w,.14*w,r.uniform(.59,2.8,(n,1)),'forelock',2)


def tendrils(h,sign):
    """Fine locks follow the temple, with a gentle inward curl next to the ear."""
    s=h.s
    r=h.rng
    n=27 if h.full else 12
    t=np.linspace(0.,1.,20 if h.full else 13)[None,:]
    f=s.female
    scale=r.uniform(.0,1.,(n,1))
    phase=r.uniform(-P,P,(n,1))
    tilt=(5.+3.*np.sin(phase))
    end=(34.-37.*scale) if f else (45.-9.*scale)
    y=(81.+tilt)*(1.-t)+end*t
    x=sign*(68.+2.*t+tilt*np.sin(P*t)+3.8*np.sin(P*2.*t+phase)*t)
    z=(-31.-tilt)*(1.-t)-(55.+11.*np.sin(phase))*t-10.*np.sin(1.36*P*t+phase*.48)
    if not f:
        z-=15.+2.*t
    curve=np.stack([x,y,z],axis=-1)
    d=unit(curve-s.center)
    floor=s.radius(d)
    reach=np.linalg.norm(curve-s.center,axis=2)
    length=np.maximum(floor+1.7,reach)-10.*smooth(.34,0.,t)
    q=s.center+d*gaussian_filter1d(length,.68,axis=1)[:,:,None]
    w=r.uniform(.12,.48,(n,1))*(.09+(1.-t**2.4))
    h.ribbon(q,d,w,.12*w,r.uniform(.71,1.42,(n,1)),'tendrils',2)


def crown(h):
    # Cover the posterior pole. At the nape all guides turn into the knot.
    s=h.s
    n=62 if h.full else 35
    u=np.linspace(0.,1.,n)[:,None]
    t=np.linspace(0.,1.,19 if h.full else 13)[None,:]
    d=normal(1.95+2.39*u+.08*np.sin(t*P),.065+1.45*t)
    off=1.7+1.1*np.sin(t*P)-4.*smooth(.30,0.,t)-5.*smooth(.58,1.,t)
    off=off-4.*smooth(.23,.0,u)-4.*smooth(.77,1.,u)
    h.stream(d,off,.56+.23*np.sin(P*t),'crown',8)


def knot(h):
    if not h.s.c['bun_mm']:
        return
    s=h.s
    r=s.c['bun_mm']
    axis=unit(np.array([0.,.62,-.82]))
    center=s.center+axis*(s.radius(axis[None])[0]+r*.46)
    sides,count=(76,23) if h.full else (42,13)
    a=np.linspace(0.,2.*P,sides+1)[:,None]
    t=np.linspace(.001,.999,count)[None,:]
    phase=9.*a+.36*np.sin(8.*t)
    d=normal(a+2.12*t,t*P)
    q=d[..., [1,0,2]]*[1.,1.,-1.]
    scale=np.array([1.16,1.,.93])
    p=center+q*scale*(r+(.64*np.cos(phase))*np.sin(P*t))[...,None]
    n=unit(q/scale+.13*np.sin(phase)[...,None]*np.gradient(q,axis=0))
    idx=np.arange(p.size//3).reshape(-1,count)
    uv=chart(.13+.74*(1.-abs(np.arange(sides+1)[:,None]%16-8)/8),.12+.75*t)
    h.part(p.reshape(-1,3),quads(idx),n.reshape(-1,3),.75+.22*np.cos(phase),uv.reshape(-1,2),'knot')


def tile(doc,buf,uv,f):
    """Store the long-axis fibre pigment field in the existing V10 island."""
    x,y,r,b=TILE
    bank=uv[f]
    overlap=(bank.min(1)<np.array([r+8,b+8])/2048.).all(1)&(bank.max(1)>np.array([x-8,y-8])/2048.).all(1)
    require(not overlap.any(),'Hair atlas overlaps another region')
    def read(i):
        block=doc['bufferViews'][doc['images'][i]['bufferView']]
        j=block['byteOffset']
        return block,np.array(Image.open(BytesIO(buf[j:j+block['byteLength']])))
    def save(block,a):
        nonlocal buf
        data=png(a)
        block.update(byteOffset=len(buf),byteLength=len(data))
        buf+=data
    block,albedo=read(2)
    require(albedo.shape==(2048,2048,4),'Expected 2K base color')
    rng=np.random.default_rng(11063)
    v,u=np.indices((b-y,r-x))
    hair=gaussian_filter(rng.standard_normal((512,144)),(39,.61),mode='wrap')
    warp=.72*np.sin(.016*v+.013*u)+.36*np.sin(.023*v-.05*u)
    noise=map_coordinates(hair,[v,u+warp],mode='wrap')
    noise/=noise.std()
    value=178.+38.*noise+17.*np.cos(2.5*(u+warp))
    albedo[y:b,x:r,:3]=np.clip(value[:,:,None],61,255)
    albedo[y:y+30,x:x+25,:3]=166
    save(block,albedo)
    block,orm=read(0)
    require(orm.shape==(1024,1024,4),'Expected 1K optical map')
    box=orm[y//2:b//2,x//2:r//2]
    box[:]=[233,209,255,0]
    box[:,:,1]=np.clip(211.-31.*noise[::2,::2],134.,245.)
    box[:15,:13]=[226,221,0,0]
    save(block,orm)
    return buf


def groom(p,actor,config,level):
    h=Layers(Scalp(p,actor,config),level)
    h.lining()
    for sign in (-1.,1.):
        flanks(h,sign)
        sweep(h,sign)
        edge(h,sign)
        tendrils(h,sign)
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
    for target in prim['targets']:
        for index in target.values():
            old=read(index)
            streams[index]=np.vstack([old,np.zeros((len(q),old.shape[1]),old.dtype)])
    buf=tile(doc,buf,read(a['TEXCOORD_0']),prior)
    doc['asset']['copyright']+=' AGE procedural hair V11.'
    stats=dict(version=11,level=level,config=cfg,vertices=len(q),triangles=len(f),groups=h.counts,
               max_y_mm=float(q[:,1].max()),min_y_mm=float(q[:,1].min()))
    return repack(doc,buf,streams),stats

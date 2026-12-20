"""Bake procedural combed hair on an animated AGE V9 head, lengths in millimetres."""
from io import BytesIO
from pathlib import Path
import json

import numpy as np
from scipy.interpolate import CubicSpline,PchipInterpolator
from scipy.ndimage import gaussian_filter, map_coordinates
from scipy.spatial import ConvexHull
from PIL import Image

from nose_portrait import png
from nose_v5_mesh import parse,channel,repack
from nose_views import CENTRES
from surface import smooth
from verify import require

SPEC=Path(__file__).with_suffix('.at')
# A previously empty strip of the 2K color atlas. Guard both halves of UV seams.
TILE=(32,980,176,1492)
P=np.pi


def unit(v):
    return v/np.maximum(np.linalg.norm(v,axis=-1,keepdims=True),1.e-10)


def normal(a,i):
    return np.stack(np.broadcast_arrays(np.sin(a)*np.sin(i),np.cos(i),np.cos(a)*np.sin(i)),axis=-1)


def check(c):
    require(set(c)=={'part','volume','hairline_mm','tint','seed','bun_mm'},'Hair parameter names')
    for k,low,high in [('part',-.5,.5),('volume',.7,1.2),('hairline_mm',-5.,6.),('bun_mm',0.,38.)]:
        require(type(c[k]) in (int,float) and low<=c[k]<=high,'Hair parameter '+k)
    require(type(c['seed']) is int and 0<=c['seed']<2**32 and
            len(c['tint'])==3 and all(type(x) in (int,float) and .004<x<=.24 for x in c['tint']),'Hair tint or seed')


class Scalp:
    """Project comb paths to the subject's own scalp, excluding the ear lobes."""
    def __init__(self,p,actor,c):
        self.female=actor=='f1'
        self.c=c
        self.center=np.array([0.,52.,-87. if self.female else -100.])
        self.hi=p[:,1].max()
        x,y,z=(p-self.center).T
        ear=(abs(x)>65.)&(y<-.2)&(abs(z)<32.)
        crown=(y>-105.)&(abs(x)<101.)&((z<52.)|(y>-.1))&~ear
        support=p[crown]-self.center
        face=ConvexHull(support).equations
        require(len(face)>250 and max(face[:,3])<-35. and 141.<self.hi<157.,'Expected registered head')
        # Radius of the hull at sampled ray directions. Limit temporary matrices.
        dual=(face[:,:3]/-face[:,3:]).T
        a,i=np.meshgrid(np.linspace(-P,P,169),np.linspace(0.,3.,97))
        rays=normal(a,i).reshape(-1,3)
        r=np.concatenate([1./(chunk@dual).max(1) for chunk in np.array_split(rays,16)])
        self.map=gaussian_filter(r.reshape(a.shape),.64,mode=('nearest','wrap'))
        # Blend extra knots into the ear notch. The sideburn descends in front
        # of the ear. An undercut keeps the pinna clear when the head turns.
        self.line=PchipInterpolator(
            [0.,.20,.43,.66,.77,.91,1.05,1.17,1.235,1.315,1.40,1.54,1.73,1.86,1.96,2.12,2.36,2.7,P],
            [1.12,1.085,1.072,1.12,1.18,1.25,1.41,1.58,1.88,1.82,1.64,1.55,1.55,1.68,1.86,2.03,2.18,2.30,2.33])
    def radius(self,d):
        a=np.arctan2(d[...,0],d[...,2])
        i=np.arccos(d[...,1].clip(-1.,1.))
        return map_coordinates(self.map,np.stack([32*i,(a/P+1.)*84]),order=1,mode='nearest')
    def hairline(self,a):
        x=abs(a)
        tilt=(.027 if self.female else -.006)*np.sin(3*a)
        small=.009*np.cos(27*a)+.007*np.sin(57*a)+.003*np.cos(91*a)
        return self.line(x)+tilt+small+(.024 if self.female else -.021)*smooth(1.1,.7,x)-self.c['hairline_mm']*.011
    def depth(self,d):
        a=np.arctan2(d[...,0],d[...,2])
        i=np.arccos(d[...,1].clip(-1.,1.))
        left=smooth(0.,-.70,d[...,0])
        front=smooth(-.15,.7,d[...,2])
        top=smooth(.15,.75,d[...,1])
        if self.female:
            bulk=6.3+1.8*top+2.25*front+3.3*smooth(1.62,2.8,abs(a))*smooth(2.25,1.85,i)
        else:
            bulk=4.2+5.3*top+(4.3+4.*left)*front
        margin=(self.hairline(a)-i)*90.
        # Parting recedes towards crown, the central seam follows a bowed path.
        part=self.c['part']*(.96+.18*d[...,2])
        divide=1.-.32*np.exp(-((d[...,0]-part)/.053)**2)*front
        taper=smooth(-2.,17.,margin)
        return self.c['volume']*bulk*taper*divide-.9*(1.-taper)
    def surface(self,d,relief=0.):
        return self.center+d*(self.radius(d)+self.depth(d)+relief)[...,None]


def quads(index):
    a=index[...,:-1,:-1].ravel()
    b=index[...,1:,:-1].ravel()
    c=index[...,1:,1:].ravel()
    d=index[...,:-1,1:].ravel()
    return np.vstack([np.c_[a,b,c],np.c_[a,c,d]])


class Layers:
    def __init__(self,scalp,level):
        self.s=scalp
        self.full=level=='full'
        self.parts=[]
        self.rng=np.random.default_rng(scalp.c['seed'])
        self.counts={}
        self.tint=np.array(scalp.c['tint'])
    def part(self,p,f,n,dye,uv,name):
        require(np.isfinite(p).all() and np.all(np.linalg.norm(n,axis=1)>.95),'Invalid '+name+' path')
        cross=np.cross(p[f[:,1]]-p[f[:,0]],p[f[:,2]]-p[f[:,0]])
        mask=(cross*n[f].sum(1)).sum(1)<0.
        f[mask]=f[mask,::-1]
        f=f[np.linalg.norm(cross,axis=1)>.00002]
        self.parts.append((p,f,unit(n),dye.reshape(-1,1)*self.tint,uv))
        self.counts[name]=self.counts.get(name,0)+len(f)
    def sheet(self,p,f,n,dye,name):
        uv=np.tile([.069,.695],(len(p),1))
        self.part(p,f,n,dye,uv,name)
    def lining(self):
        # Closed crown and periodic lateral boundary. A narrow rolled edge
        # turns into the skin to avoid a rim of bright floating triangles.
        cols,rows=(208,30) if self.full else (132,20)
        a=np.linspace(-P,P,cols,endpoint=False)
        t=np.r_[np.linspace(.02,.89,rows-6),.92,.949,.97,.982,.994,1.0]
        d=normal(a,t[:,None]*self.s.hairline(a))
        d=np.vstack(([[0.,1.,0.]],d.reshape(-1,3)))
        u=np.r_[0.,np.repeat(t,cols)]
        idx=np.arange(1,len(d)).reshape(rows,cols)
        f=quads(np.c_[idx,idx[:,0]])
        f=np.vstack([f,np.c_[np.zeros(cols,int),idx[0],np.roll(idx[0],-1)]])
        r=self.s.surface(d,-.84-3.6*smooth(.978,1.,u))
        dark=(.28+.15*smooth(.75,.96,u)+.60*smooth(.94,1.,u))
        self.sheet(r,f,d,dark,'scalp')
    def ribbons(self,center,guides,width,bulge,shade,name,cols=5):
        # Build smooth disjoint convex strands in a transported frame. Tube
        # direction remains aligned to the atlas along varying lock length.
        rows,length=center.shape[:2]
        t=np.linspace(0.,1.,length)[None,:,None]
        x=np.linspace(-1.,1.,cols)[None,None,:]
        tang=unit(np.gradient(center,axis=1))
        side=unit(np.cross(tang,guides))
        n=unit(np.cross(side,tang))
        edge=side[:,:,None,:]
        out=n[:,:,None,:]
        w=np.broadcast_to(np.asarray(width),(rows,length))[:,:,None]
        b=np.broadcast_to(np.asarray(bulge),(rows,length))[:,:,None]
        p=center[:,:,None,:]+edge*(w*x)[...,None]+out*(b*(1.-x*x))[...,None]
        normal=unit(out+edge*(x*(np.minimum(1.,b/(w+.01))+.06))[...,None])
        r=self.rng
        multi=r.uniform(.76,1.18,(rows,1,1))
        value=np.broadcast_to(np.asarray(shade),(rows,length))[:,:,None]*multi*(1.-.31*x*x)
        # Hairline strips use the same guarded flat island as the tiny lashes.
        if cols<=2:
            uv=np.tile([.069,.695],(p.size//3,1))
        else:
            bias=r.uniform(-.13,.13,(rows,1,1))
            start=r.uniform(.00,.17,(rows,1,1))
            x0,y0,x1,y1=TILE
            s=(.5+bias+x*.292)
            v=start+.74*t
            uv=np.stack(np.broadcast_arrays(s*(x1-x0)+x0,v*(y1-y0)+y0),-1).reshape(-1,2)/2048.
        index=np.arange(p.size//3).reshape(p.shape[:-1])
        self.part(p.reshape(-1,3),quads(index),normal.reshape(-1,3),value,uv,name)
    def finish(self):
        p,f,n,color,uv=zip(*self.parts)
        offset=np.cumsum([0]+[len(x) for x in p[:-1]])
        return np.vstack(p),np.vstack([v+i for i,v in zip(offset,f)]),np.vstack(n),np.vstack(color),np.vstack(uv)


def comb(h):
    s=h.s
    r=h.rng
    female=s.female
    anchor=s.c['part']
    # Flowing curtains divide on an eccentric part and taper towards the
    # temples. Short styles lift at the part and brush across the brow.
    for sign in (-1.,1.):
        count=36 if h.full else 23
        u=np.linspace(.0,1.,count)+r.uniform(-.008,.008,count)
        wave=r.uniform(-.05,.05,count)
        ratio=1. if sign<0 else .72
        end_len=.18 if female else .07
        root_angle=np.linspace(1.135,-.72,count)+wave
        x=anchor*(.73+.26*np.cos(u*2.8))+.012*sign
        angle=np.cos(root_angle)
        root=unit(np.stack([x,angle,np.sin(root_angle)],axis=-1))
        d1=unit(root+np.array([sign*.39,.16,.16])*ratio)
        a1=(.56 if sign<0 else .87)+u*1.03
        i1=(1.08 if female else .96)-u*.85+.15*u**3+wave
        d2=normal(sign*a1,i1)
        a2=(1.06 if female else 1.18)+u*1.13
        i2=(1.42 if female else 1.50)-u*.92+wave
        d3=normal(sign*a2,i2)
        d4=normal(sign*(1.67+u*.72),1.36-.60*u+wave)
        d5=normal(sign*(2.34+.54*u),1.20-.23*u+wave)
        d6=normal(sign*(3.06-.14*u),1.04-.10*u+wave)
        if female:
            knots=[0.,.10,.24,.41,.61,.83,1.]
            path=np.stack([root,d1,d2,d3,d4,d5,d6],axis=1)
        else:
            knots=[0.,.18,.46,.79,1.]
            path=np.stack([root,d1,d2,d3,d4],axis=1)
        total=(36 if female else 28) if h.full else (23 if female else 17)
        t=np.linspace(0.,1.,total)
        rays=unit(CubicSpline(knots,path,axis=1)(t))
        phase=r.uniform(0.,6.,(count,1))
        rise=(2.8 if female else 4.3)*r.uniform(.6,1.55,(count,1))*np.sin(P*t)**.71
        rise+=np.sin(15.*t+phase)*.54
        rise-=smooth(.81,1.,t)*(1.1 if female else 9.8)
        rise-=2.*smooth(.10,0.,t)
        if not female:
            rise+=r.uniform(.3,3.,(count,1))*np.exp(-((t-.40)/.22)**2)-1.2
        a=gaussian_filter(s.surface(rays,rise+1.35),(0.,1.,0.))
        width=(5.1 if h.full else 7.5)*r.uniform(.77,1.52,(count,1))*(end_len+.95*np.sin(P*t)**.45)
        value=.37+.83*np.sin(P*t)**.62
        h.ribbons(a,rays,width,np.minimum(1.26,width*.21),value,'sweep',5 if h.full else 4)
        # Isolated daughter strands break the recessed edge of each lock.
        if h.full:
            for j in range(3):
                across=unit(np.cross(np.gradient(a,axis=1),rays))
                tangle=r.uniform(-1.,1.,(count,1))+.15*np.sin(phase+11*t+j)
                gain=r.uniform(1.1,3.3,(count,1))*np.sin(t*P)**.68
                center=a+across*(width*tangle)[...,None]+rays*gain[...,None]
                h.ribbons(center,rays,.085+.06*np.sin(t*P),0.,r.uniform(.78,1.87,(count,1)),'wisp',2)

        # Shorter independent side and nape rows underneath the long top locks.
        count=38 if h.full else 25
        a0=np.linspace(.65,3.09,count)+r.uniform(-.023,.023,count)
        i0=s.hairline(a0*sign)
        q=np.linspace(0.,1.,16 if h.full else 11)
        phase=r.uniform(0.,6.,(count,1))
        slope=r.uniform(-.1,.1,(count,1))*np.sin(q*P)
        if female:
            a=a0[:,None]+(P-a0[:,None])*(.22*q+.73*q**1.8)+slope
            i=i0[:,None]+(1.13-i0[:,None])*q+.08*np.sin(6.*q+phase)*np.sin(q*P)
            i=np.minimum(i,s.hairline(sign*a.clip(0.,P))+.10)
        else:
            a=a0[:,None]+np.minimum(.36,P-a0[:,None])*q+slope
            i=i0[:,None]-(1.31+.21*np.sin(phase))*q
        rays=normal(sign*a,i)
        lift=-1.1+np.sin(P*q)**.55*r.uniform(1.,3.8,(count,1))+.29*np.sin(q*13.+phase)-3.*smooth(.64,1.,q)
        width=(6.2 if h.full else 8.8)*r.uniform(.7,1.33,(count,1))*(.13+np.sin(P*q)**.48)
        h.ribbons(gaussian_filter(s.surface(rays,lift+1.),(0.,.68,0.)),rays,width,.82*np.sin(P*q),1.05-.63*q,'sides',5 if h.full else 4)


def fringe(h):
    """Guide locks lifted at the part and released at the temples."""
    s=h.s
    r=h.rng
    female=s.female
    for sign in (-1.,1.):
        N=18 if h.full else 10
        t=np.linspace(0.,1.,26 if h.full else 17)
        u=(np.linspace(0.,1.,N)+r.uniform(-.05,.05,N))[:,None]
        part=81.*s.c['part']
        x=part+sign*r.uniform(-.75,.75,(N,1))
        near=np.hstack([x,97.+34.*u,1.-22.*u])
        if female:
            paths=[near,
                np.hstack([.62*x+sign*(15.+4.*u),100.+34.*u,13.-24.*u]),
                np.hstack([.22*x+sign*(38.+5.*u),91.+33.*u,9.-23.*u]),
                np.hstack([sign*(58.+5.*u),72.+33.*u,-1.-23.*u]),
                np.hstack([sign*(70.+5.*u),53.+32.*u,-18.-19.*u]),
                np.hstack([sign*(76.+7.*u),34.+33.*u,-44.-29.*u]),
                np.hstack([sign*(73.+7.*u),12.+42.*u,-60.-34.*u])]
        elif sign<0:
            paths=[near,
                np.hstack([.65*x-5.-4.*u,109.+32.*u,18.-24.*u]),
                np.hstack([.24*x-17.-8.*u,100.+41.*u,18.-24.*u]),
                np.hstack([-.10*x-41.-6.*u,82.+39.*u,9.-25.*u]),
                np.hstack([-52.-8.*u,74.+33.*u,5.-23.*u]),
                np.hstack([-66.-8.*u,65.+31.*u,-10.-25.*u]),
                np.hstack([-70.-7.*u,50.+35.*u,-33.-27.*u])]
        else:
            paths=[near,
                np.hstack([.6*x+24.+u,100.+32.*u,11.-23.*u]),
                np.hstack([.4*x+39.+2.*u,93.+33.*u,5.-24.*u]),
                np.hstack([.1*x+60.+2.*u,80.+32.*u,-4.-21.*u]),
                np.hstack([71.+4.*u,68.+32.*u,-17.-19.*u]),
                np.hstack([75.+5.*u,56.+33.*u,-35.-22.*u]),
                np.hstack([73.+6.*u,42.+33.*u,-55.-24.*u])]
        controls=np.stack(paths,axis=1)
        count=3 if h.full else 1
        for group in range(count):
            knots=controls+r.normal(0.,.86,controls.shape)
            curve=CubicSpline(np.linspace(0.,1.,len(paths)),knots,axis=1)(t)
            normal=unit(curve-s.center)
            # A lock may lift freely, but the interior must clear the scalp.
            front=.82*np.sin(P*t)**.6
            lift=1.6+1.9*front+r.uniform(-.6,1.3,(N,1))
            dist=np.maximum(s.radius(normal)+s.depth(normal)+lift,
                            np.linalg.norm(curve-s.center,axis=2))
            if group==0:
                # Set the root under the crown and narrow the terminal flyaway.
                dist-=5.5*smooth(.15,0.,t)
                dist-=8.*smooth(.69,1.,t)
            else:
                dist+=r.uniform(1.,4.,(N,1))*front-12.*smooth(.18,0.,t)-6.*smooth(.82,1.,t)
            dist=gaussian_filter(dist,(.2,1.15))
            dist=np.minimum(dist,s.radius(normal)+s.depth(normal)+7.4)
            centers=s.center+normal*dist[:,:,None]
            halfwidth=(4.0 if h.full else 6.0)*r.uniform(.69,1.48,(N,1))*(.06+np.sin(P*t)**.64)
            if group:
                halfwidth*=.06
            tone=.54+.55*np.sin(P*t)**.64
            h.ribbons(centers,normal,halfwidth,.19*halfwidth,tone,'forelock',2 if group else 6)

        # Loose tendrils at the cheeks. A few cropped fine locks on the male.
        N=16 if h.full else 7
        x0=sign*r.uniform(62.,68.,(N,1))
        y0=r.uniform(64.,84.,(N,1))
        z0=r.uniform(-20.,-8.,(N,1)) if female else r.uniform(-43.,-36.,(N,1))
        ends=r.uniform(-39.,27.,(N,1)) if female else r.uniform(34.,53.,(N,1))
        x=x0*(1.-t)+sign*(66.+r.uniform(-4.,4.,(N,1)))*t+sign*(4.+r.uniform(-3.,3.,(N,1)))*np.sin(P*t)
        z=z0+(r.uniform(-34.,-14.,(N,1)) if female else r.uniform(-17.,-11.,(N,1)))*t+5.*np.sin(2.*P*t)
        y=y0+(ends-y0)*t
        q=np.stack([x,y,z],axis=2)
        axis=unit(q-s.center)
        radius=np.maximum(np.linalg.norm(q-s.center,axis=-1),s.radius(axis)+1.7)
        q=s.center+(radius-3.1*smooth(.31,0.,t))[:,:,None]*axis
        width=r.uniform(.11,.61 if female else .30,(N,1))*(1.-t**1.9)+.03
        h.ribbons(q,axis,width,.15*width,1.12,'tendril',3)
        # Narrow baby hairs follow the main hairline, breaking the broad edge.
        groups=18 if h.full else 8
        wave=r.uniform(.26,.84,(groups,1))
        path=np.stack(paths,axis=1)
        start=np.tile(path[:1],(groups,1,1))
        start[:,:,1]-=r.uniform(2.,6.,(groups,1))
        start[:,:,0]+=r.uniform(-3.,3.,(groups,1))
        route=CubicSpline(np.linspace(0.,1.,len(paths)),start,axis=1)(t)
        c=unit(route-s.center)
        rad=s.radius(c)
        rs=np.linalg.norm(route-s.center,axis=2)
        depth=np.minimum(rad+9.,np.maximum(rad+1.,rs))
        depth-=smooth(.22,0.,t)*4.+smooth(.71,1.,t)*7.
        center=s.center+c*gaussian_filter(depth,(0.,.7))[:,:,None]
        h.ribbons(center,c,(.07+.33*wave)*np.sin(P*(.02+.96*t)),0.,1.22,'baby',2)


def parting(h):
    """A continuous smooth part under the separate, exposed guide hairs."""
    s=h.s
    r=h.rng
    n=42 if h.full else 24
    t=np.linspace(0.,1.,17 if h.full else 13)
    for sign in (-1.,1.):
        u=np.linspace(.0,1.,n)[:,None]
        root=s.c['part']*(1.-.35*u)+.006*sign
        length=.74-root*.58*sign
        x=root+sign*length*t
        a=1.095-1.53*u
        a=a+(.05+.15*u)*np.sin(t*P)-.04*t
        y=np.sqrt(1.-x**2)
        d=np.stack([x,y*np.cos(a),y*np.sin(a)],axis=2)
        ramp=smooth(.015,.46,t)
        margin=3.4*np.sin(t*P)**.75+r.uniform(-.8,.8,(n,1))*np.sin(t*P)
        margin+=.37*np.sin(t*12.+u*8.)-5.*smooth(.75,1.,t)
        radial=s.radius(d)
        depth=s.depth(d)
        off=np.maximum(depth+margin,(6.7+2.*t)*smooth(.03,.2,u))
        off-=1.4*smooth(.11,.0,t)
        off-=3.0*smooth(.12,.0,u)
        if not s.female:
            off+=smooth(.0,.26,t)*smooth(.7,.28,u)*2.4
        p=s.center+d*gaussian_filter(radial+off,(.58,.76))[:,:,None]
        w=r.uniform(2.45,4.55,(n,1))*(1. if h.full else 1.65)
        h.ribbons(p,d,w*(.72+.28*np.sin(P*t)**.5),.26+.55*ramp,.46+.62*ramp,'part',4)


def crown(h):
    # Feed the crown into the whorl, breaking the otherwise glossy pole.
    s=h.s
    r=h.rng
    n=25 if h.full else 15
    t=np.linspace(0.,1.,19 if h.full else 13)
    u=np.linspace(0.,1.,n)[:,None]
    start=.09+s.c['part']*.20
    for sign in (1.,-1.):
        bearing=sign*(.26+u*2.68)
        aperture=.8+u*.34
        root=np.tile([start,.94,-.08],(n,1))
        d1=normal(bearing[:,0],aperture[:,0]*.46)
        tip=normal(bearing[:,0]+sign*.49,aperture[:,0])
        d=unit(CubicSpline([0.,.37,1.],np.stack([root,d1,tip],1),axis=1)(t))
        lift=r.uniform(1.,4.9,(n,1))*np.sin(P*t)**.6-.27-4.*smooth(.77,.98,t)
        p=gaussian_filter(s.surface(d,lift),(0.,1.,0.))
        w=(.06+np.sin(t*P)**.7)*r.uniform(4.2,7.2,(n,1))
        h.ribbons(p,d,w,.16*w,.43+.48*np.sin(P*t),'whorl',4)


def accents(h):
    # Soft asymmetric front silhouette. Stagger the head-on flyaway endpoints.
    s=h.s
    r=h.rng
    n=14 if h.full else 7
    t=np.linspace(0.,1.,23 if h.full else 13)
    u=np.linspace(0.,1.,n)[:,None]
    shift=80.*s.c['part']
    for side in (-1.,1.):
        x=side+shift
        low=s.female or side>0.
        path=[[x,99.,.2],[x*.56+side*19.,104.,17.],[x*.27+side*39.,88.,17.],
              [side*59.,69.,2.],[side*66.,57.,-11.],[side*72.,39.,-29.]]
        if not low:
            path=[[x,105.,-1.],[17.,108.,19.],[-6.,97.,23.],[-32.,83.,19.],[-52.,69.,9.],[-64.,60.,-8.]]
        q=np.tile(np.array(path),(n,1,1))
        q[:,:,1]+=u*14.-(3.5 if low else 7.)
        q[:,:,0]+=r.uniform(-2.,2.,(n,1))
        q[:,:,2]+=np.sin(P*u)*2.
        curve=CubicSpline(np.linspace(0.,1.,len(path)),q+r.normal(0.,.82,q.shape),axis=1)(t)
        d=unit(curve-s.center)
        radius=s.radius(d)
        length=np.maximum(radius+2.,np.linalg.norm(curve-s.center,axis=2))
        length=np.minimum(length,radius+s.depth(d)+12.5)
        length-=4.*smooth(.11,0.,t)
        centers=s.center+d*gaussian_filter(length,(0.,.66))[:,:,None]
        w=(.012+np.sin(t*P)**.62)*r.uniform(.10,.57 if low else .94,(n,1))
        h.ribbons(centers,d,w,w*.19,1.01,'fringe',3)


def knot(h):
    s=h.s
    if not s.c['bun_mm']:
        return
    radius=s.c['bun_mm']
    # A coiled knot tucked behind the parietal ridge. Overlap its base
    # with the gathered comb paths, keeping the nape unobstructed.
    axis=unit(np.array([0.,.68,-.76]))
    center=s.center+axis*(s.radius(axis[None])[0]+radius*.63)
    scale=np.array([1.16,1.,.94])*radius
    count=26 if h.full else 18
    a=np.arange(count)*2.*P/count
    t=np.linspace(.001,1.-.001,20 if h.full else 14)
    theta=a[:,None]+t*2.5
    d=normal(theta,t*P)
    rot=np.array([[0.,1.,0.],[1.,0.,0.],[0.,0.,-1.]])
    q=d@rot
    h.ribbons(center+q*scale,unit(q/scale),1.2+radius*5./count*np.sin(P*t),1.2*np.sin(P*t),
              .47+.52*np.sin(P*t),'knot',6)
    # Fill the small gaps between turns of the knot.
    verts=(center+q*(scale-.5)).reshape(-1,3)
    f=quads(np.vstack([np.arange(count*len(t)).reshape(count,len(t)),np.arange(len(t))]))
    h.sheet(verts,f,q.reshape(-1,3),np.full(len(verts),.28),'knot')


def flyaways(h):
    s=h.s
    r=h.rng
    for sign in (-1.,1.):
        count=252 if h.full else 94
        a=np.r_[r.uniform(.02,1.35,count//2),r.uniform(1.26,3.14,count-count//2)]
        i=s.hairline(sign*a)
        t=np.linspace(0.,1.,9 if h.full else 6)
        lift=r.uniform(.42,2.65,(count,1))*np.sin(t*P)**.9
        shift=r.uniform(.03,.26,(count,1))*t
        inc=i[:,None]+r.uniform(-.018,.033,(count,1))*(1.-t)-r.uniform(.14,.42,(count,1))*t
        d=normal(sign*(a[:,None]+shift),inc)
        center=s.surface(d,lift-.08)
        w=r.uniform(.04,.14,(count,1))*(.16+np.sin(P*t)**.65)
        h.ribbons(center,d,w,0.,.7+.4*t,'fine',2)


def tile(doc,buf,uv,f):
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
    rng=np.random.default_rng(62014)
    v,u=np.indices((b-y,r-x))
    hair=gaussian_filter(rng.standard_normal((512,144)),(36,.38),mode='wrap')
    warp=1.2*np.sin(.016*v+.135*u)+.71*np.sin(.031*v-.07*u)
    noise=map_coordinates(hair,[v,u+warp],mode='wrap')
    noise/=noise.std()
    value=189.+37.*noise+13.*np.cos(.63*(u+warp))+.7*warp
    albedo[y:b,x:r,:3]=np.clip(value[:,:,None],72,255)
    save(block,albedo)
    block,orm=read(0)
    require(orm.shape==(1024,1024,4),'Expected 1K optical map')
    box=orm[y//2:b//2,x//2:r//2]
    box[:]=[244,188,0,0]
    box[:,:,1]=np.clip(210.-27.*noise[::2,::2],130.,245.)
    save(block,orm)
    return buf


def bake(blob:bytes,actor:str,*,level='full',config=None):
    """Append head-weighted hair while preserving all original rows and actions."""
    require(actor in CENTRES and level in ('full','medium'),'Unknown actor or hair level')
    cfg=config if config is not None else json.loads(SPEC.read_text(encoding='utf8'))[actor]
    check(cfg)
    doc,buf=parse(blob)
    mesh,=doc['meshes']
    prim,=mesh['primitives']
    require(doc['nodes'][0]['name']==actor,'Actor mismatch')
    a=prim['attributes']
    require(set(a)=={'POSITION','NORMAL','COLOR_0','TEXCOORD_0','JOINTS_0','WEIGHTS_0'},'Expected V9 attributes')
    read=lambda idx:channel(doc,buf,idx)
    origin=np.array(CENTRES[actor])*1000.
    p=read(a['POSITION']).astype(float)*1000.-origin
    require(np.all(read(a['JOINTS_0'])==[0,1,0,0]),'Unregistered head rig')
    prior=read(prim['indices']).reshape(-1,3)
    h=Layers(Scalp(p,actor,cfg),level)
    h.lining()
    comb(h)
    crown(h)
    parting(h)
    fringe(h)
    flyaways(h)
    accents(h)
    knot(h)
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
    doc['asset']['copyright']+=' AGE procedural hair V10.'
    stats=dict(version=10,level=level,config=cfg,vertices=len(q),triangles=len(f),groups=h.counts,
               max_y_mm=float(q[:,1].max()),min_y_mm=float(q[:,1].min()))
    return repack(doc,buf,streams),stats

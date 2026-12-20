"""Scalp-bound anti-aliased root geometry for AGE's existing anisotropic atlas."""
import json
from pathlib import Path

import numpy as np

from face_v13_hair import (Scalp as Base,Layers as BaseLayers,seed,unit,normal,
                           flanks,over,edge,fringe,sideburn,crown,knot,check,tile,P)
from nose_v5_mesh import parse,channel,repack
from nose_views import CENTRES
from surface import smooth
from verify import require

SPEC=Path(__file__).with_suffix('.at')


class Scalp(Base):
    def hairline(self,a):
        t=np.abs(a)
        fringe=(.015*np.sin(7.7*a+.47)+.009*np.cos(13.*a-.8)+.006*np.sin(29.*a+2.))
        rise=(.040 if self.female else .026)*smooth(.10,.34,t)*smooth(1.2,.78,t)
        return super().hairline(a)+fringe*smooth(1.26,.42,t)+rise+.020*np.exp(-((t-1.56)/.20)**2)


def filtered_width(w):
    # Half-width in mm. At ~3 px/mm, tapering linearly to zero creates
    # an unstable sequence of isolated fragments. Widen the final strips
    # and compensate with a brown, lower-contrast pigment at the tips.
    return np.sqrt(np.square(w)+.128**2)


class Layers(BaseLayers):
    def ribbon(self,tracks,guides,width,relief,dye,name,cols=3):
        if name in ('roots','sideburn','ear_soft','edge_guard','wisps','flyaway','parting'):
            if name=='sideburn':
                # Group the temple tips so the ear does not end in isolated
                # black pixels. Length and bow vary across local bundles.
                t=np.linspace(0.,1.,tracks.shape[1])[None,:]
                idx=np.arange(len(tracks))[:,None]
                tracks=tracks.copy()
                tracks[:,:,1]+=t**2*(5.1+3.1*np.sin(.67*idx))
                tracks[:,:,2]+=t**2*(1.8+1.52*np.cos(.72*idx))
            if name in ('flyaway','wisps'):
                tracks=tracks-guides*(1.52+.4*np.sin(tracks[:,:,0]*.28))[...,None]
            effective=filtered_width(width)
            amount=1.-width/effective
            tint=1.+amount*(4.8 if name=='sideburn' else 2.45)
            dye=dye*tint
            width=effective*smooth(.0,.05,width)*.92+.01
        if name.endswith('_filaments'):
            width=np.sqrt(width**2+.085**2)
            dye=.64*dye+.35
            tracks=tracks-guides*.47
        if name in ('comb_locks','temple_locks'):
            relief*=.81
        super().ribbon(tracks,guides,width,relief,dye,name,cols)

    def part(self,p,f,n,dye,uv,name):
        if name in ('comb','comb_locks','comb_filaments','temple','temple_filaments','temple_locks',
                    'forelock','parting','flyaway','wisps'):
            d=unit(p-self.s.center)
            m=self.s.margin(d)
            a=np.arctan2(d[:,0],d[:,2])
            front=smooth(1.20,.64,abs(a))*smooth(30.,4.,m)
            # Shift all companions together, before lowering the sheet edge.
            p=p.copy()
            if name in ('flyaway','forelock','wisps'):
                overhang=np.maximum(-m-1.,0.)
                p[:,1]+=front*np.minimum(.53*overhang,4.9)
            p[:,1]+=front*(.84*np.cos(10.*a)+.41*np.sin(16.*a+1.2)+.17*np.cos(31.*a))
            temple=smooth(1.09,1.55,abs(a))*smooth(2.63,1.94,abs(a))*smooth(50.,17.,m)
            if name in ('comb','temple'):
                p-=d*(temple*2.16+front*1.26)[:,None]
            else:
                p-=d*(temple*1.24)[:,None]
            n=unit(n*.84+d*.16)
        super().part(p,f,n,dye,uv,name)
        if name in ('forelock','flyaway','wisps','sideburn','roots','edge_guard','ear_soft','ear_taper','parting'):
            pts,_,_,pigment,_=self.parts[-1]
            ray=unit(pts-self.s.center)
            rim=smooth(9.,-2.,self.s.margin(ray))
            if name=='sideburn':
                rim=np.maximum(rim,smooth(51.,21.,pts[:,1]))
            alpha=rim*(.64 if name=='sideburn' else .23 if name=='wisps' else .12)
            pigment[:]=pigment*(1.-alpha[:,None])+alpha[:,None]*[.48,.29,.21]


def blend(h,sign):
    # Each group of shorts converges to a longer guide along the temple,
    # crossing the boundary between the top wave and lateral lining.
    s=h.s
    r=seed(h,sign,23)
    m=110 if h.full else 45
    count=17 if h.full else 10
    t=np.linspace(0,1,count)[None,:]
    u=(np.arange(m)[:,None]+r.random((m,1)))/m
    end=1.24+1.08*u
    a=end-(1.-t)*r.uniform(.25,.52,(m,1))+.049*np.sin(P*t)
    tilt=s.hairline(sign*end)-r.uniform(.045,.20,(m,1))-(1.-t)*r.uniform(.36,.64,(m,1))
    d=normal(sign*a,tilt)
    b=np.sin(t*P)
    lift=(r.uniform(1.3,3.3,(m,1))+.65*np.sin(28.*u))*b**.91-2.2*(1.-b)
    q=s.surface(d,lift)
    width=r.uniform(.24,.65,(m,1))*(b+.13)
    h.ribbon(q,d,width,.16*width,r.uniform(.8,1.27,(m,1)),'transition')


def hairline(h,sign):
    # Short roots running upward across the long, horizontal front edge.
    s=h.s
    r=seed(h,sign,44)
    m=148 if h.full else 71
    t=np.linspace(0.,1.,11 if h.full else 8)[None,:]
    u=(np.arange(m)[:,None]+r.random((m,1)))/m
    start=1.19*u
    a=start+r.uniform(.064,.245,(m,1))*t+.027*np.sin(P*t)
    angle=s.hairline(sign*start)+r.uniform(-.012,.061,(m,1))-.175*t+.012*np.sin(19.*u+3.*t)
    d=normal(sign*a,angle)
    rise=-1.95*smooth(.26,.0,t)+r.uniform(1.2,3.,(m,1))*np.sin(P*t)+.82*t
    q=s.surface(d,rise)
    width=r.uniform(.10,.24,(m,1))*(.12+np.sin(P*t)**.44)
    h.ribbon(q,d,width,0.,r.uniform(.98,1.78,(m,1)),'roots',2)


def groom(p,actor,config,level):
    h=Layers(Scalp(p,actor,config),level)
    h.lining()
    for sign in (-1.,1.):
        flanks(h,sign)
        over(h,sign)
        edge(h,sign)
        fringe(h,sign)
        sideburn(h,sign)
        blend(h,sign)
        hairline(h,sign)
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
    doc['asset']['copyright']+=' AGE procedural hair V14.'
    stats=dict(version=14,level=level,config=cfg,vertices=len(q),triangles=len(f),groups=h.counts,
               max_y_mm=float(q[:,1].max()),min_y_mm=float(q[:,1].min()))
    return repack(doc,buf,streams),stats

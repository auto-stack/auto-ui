"""V13 edge grooming. Both levels bind to the same scalp and optical atlas."""
import json
from pathlib import Path
import numpy as np

from face_v12_hair import (Scalp as Scalp12,Layers as Layers12,unit,normal,seed,
                           flanks,over,edge,crown,knot,check,tile,P,chart)
from nose_v5_mesh import parse,channel,repack
from nose_views import CENTRES
from surface import smooth
from verify import require

SPEC=Path(__file__).with_suffix('.at')


class Scalp(Scalp12):
    def hairline(self,a):
        # Rounded temple instead of the sharp junction with the rear cap.
        t=abs(a)
        ear=np.exp(-((t-1.56)/.26)**2)
        back=np.exp(-((t-1.99)/.32)**2)
        return super().hairline(a)+.153*ear+.022*back+.008*np.sin(14.*a)*smooth(1.1,2.,t)

    def depth(self,d):
        angle=np.abs(np.arctan2(d[...,0],d[...,2]))
        margin=self.margin(d)
        rim=smooth(1.26,1.88,angle)*smooth(18.,.0,margin)
        return super().depth(d)-rim*(2.28 if self.female else 2.9)


class Layers(Layers12):
    def part(self,p,f,n,dye,uv,name):
        # Expose fine glints along tapered locks, with lower contrast at
        # their ends. Sink the rigid leading sheet under the root strokes.
        if name in ('comb','comb_locks','comb_filaments'):
            delta=p-self.s.center
            d=unit(delta)
            margin=self.s.margin(d)
            a=np.abs(np.arctan2(d[:,0],d[:,2]))
            drop=smooth(1.075,1.60,a)*smooth(2.33,1.78,a)*smooth(20.,.0,margin)
            factor={'comb':4.5,'comb_locks':2.8,'comb_filaments':2.2}[name]
            p=p-d*(factor*drop)[:,None]
            if name=='comb':
                n=unit(.87*n+.13*d)
        if name=='scalp':
            # The upper ear rim gets the same anisotropy as its guard hairs.
            d=unit(p-self.s.center)
            a=np.abs(np.arctan2(d[:,0],d[:,2]))
            m=self.s.margin(d)
            s=.5+.34*np.sin(11.3*a)
            uv=chart(s,.16+.57*smooth(-3.,75.,m))
            dye=dye*(.93+.34*smooth(24.,0.,m))
        if name in ('comb_locks','comb_filaments','temple_locks','temple_filaments'):
            dye=dye*1.16
        if name=='forelock' or name=='flyaway':
            p=p-n*(.6*smooth(106.,78.,p[:,1]))[:,None]
        super().part(p,f,n,dye,uv,name)

    def ribbon(self,tracks,guides,width,relief,dye,name,cols=3):
        if name in ('comb_locks','temple_locks'):
            width=width*.80
            relief=relief*.69
        if name=='roots':
            width=width*.76
        super().ribbon(tracks,guides,width,relief,dye,name,cols)


def fringe(h,sign):
    """Oblique graduated taper around the ear. Hair lies down onto the hull."""
    s=h.s
    r=seed(h,sign,13)
    m=124 if h.full else 56
    u=(np.arange(m)[:,None]+r.random((m,1)))/m
    t=np.linspace(0.,1.,15 if h.full else 9)[None,:]
    end=1.175+u*1.58
    end+=r.normal(0.,.009,(m,1))
    arc=.072*np.sin(2.*P*t-1.2)+.018*np.sin(3.*P*t)
    # Each lock follows the side of the skull. Retain a clear ear notch.
    start=end+(.31 if s.female else -.14)+r.uniform(-.062,.042,(m,1))
    a=start*(1.-t)+t*end+arc
    lower=s.hairline(sign*end)+r.uniform(-.063,.008,(m,1))
    lower-=.037*np.exp(-((end-1.58)/.18)**2)
    tilt=lower-(1.-t)*r.uniform(.31,.58,(m,1))
    d=normal(sign*a,tilt)
    bump=np.sin(t*P)
    lift=-3.3*smooth(.34,0.,t)+r.uniform(1.,3.18,(m,1))*bump**.74
    lift+=smooth(.46,1.,t)*smooth(1.20,1.73,end)*1.87
    lift-=1.48*smooth(.86,1.,t)
    p=s.surface(d,lift)
    width=r.uniform(.23,.66,(m,1))*(.018+bump**1.25)
    h.ribbon(p,d,width,.14*width,r.uniform(.65,1.26,(m,1)),'ear_taper')
    picks=np.arange(m)
    q=p[picks].copy()
    q+=d[picks]*(r.uniform(-.32,.83,(len(q),1))*bump)[...,None]
    q[:,:,1]+=r.uniform(-1.9,1.9,(len(q),1))*t
    q[:,:,2]+=r.uniform(-3.,2.,(len(q),1))*t
    fine=r.uniform(.056,.16,(len(q),1))*(.08+bump**.78)
    h.ribbon(q,d[picks],fine,0.,r.uniform(.75,2.52,(len(q),1)),'ear_soft',2)
    # Feather backward along the curved edge, so individual roots do
    # not line up in a sawtooth where the posterior and crown fields meet.
    cut=r.uniform(1.333,2.47,(m,1))
    a=cut+t*r.uniform(.16,.34,(m,1))
    i=s.hairline(sign*a)+r.uniform(-.143,-.024,(m,1))-.048*t+.021*np.sin(5.*t+cut*19.)
    axis=normal(sign*a,i)
    height=(2.67+1.93*bump)*smooth(1.23,1.76,a)+.65*bump-1.98*smooth(.27,0.,t)
    height-=1.91*smooth(.7,1.,t)
    line=s.surface(axis,height)
    w=r.uniform(.053,.153,(m,1))*(.055+bump**.87)
    h.ribbon(line,axis,w,0.,r.uniform(.78,2.42,(m,1)),'edge_guard',2)


def sideburn(h,sign):
    s=h.s
    r=seed(h,sign,17)
    m=72 if h.full else 33
    t=np.linspace(0.,1.,19 if h.full else 9)[None,:]
    u=r.uniform(.0,1.,(m,1))
    a=1.15+.225*u+.082*(1.-t)+r.uniform(-.08,.03,(m,1))*t
    wave=np.sin(2.1*P*t+.8)*t
    a+=((.061 if s.female else .021)+r.uniform(-.028,.027,(m,1)))*wave-.044*t
    a+=r.uniform(-.066,.086,(m,1))*t**1.4-.024*np.cos(31.*u)*np.sin(P*t)
    length=(.68 if s.female else .50)+r.uniform(-.148,.145 if s.female else .053,(m,1))
    i=1.237+length*t
    d=normal(sign*a,i)
    up=-2.73*smooth(.37,.0,t)+r.uniform(.9,3.1,(m,1))*np.sin(P*t)+t*1.11
    q=s.surface(d,up)
    width=r.uniform(.089,.207 if s.female else .316,(m,1))*(.052+1.-t**1.65)
    h.ribbon(q,d,width,0.,r.uniform(.81,1.64,(m,1)),'sideburn',2)


def groom(p,actor,config,level):
    h=Layers(Scalp(p,actor,config),level)
    h.lining()
    for sign in (-1.,1.):
        flanks(h,sign)
        over(h,sign)
        edge(h,sign)
        fringe(h,sign)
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
    doc['asset']['copyright']+=' AGE procedural hair V13.'
    stats=dict(version=13,level=level,config=cfg,vertices=len(q),triangles=len(f),groups=h.counts,
               max_y_mm=float(q[:,1].max()),min_y_mm=float(q[:,1].min()))
    return repack(doc,buf,streams),stats

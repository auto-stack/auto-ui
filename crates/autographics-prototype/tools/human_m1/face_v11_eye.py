"""Registered eyelid contour, conjunctiva, lashes and refracting eye chart.

No reindexing. The same smooth map acts on the head and its accessory rows
in every adjacent target, including any additional labial movements.
"""
from pathlib import Path
import numpy as np
from scipy.spatial import cKDTree
from face_v6_model import rotate,surface_component
from face_v8_eyes import UPPER,LOWER,curve
from face_v8_topology import geometric
from face_v10_motion import NAMES
from mv_measure import read_json
from nose_v5_mesh import parse,channel,repack
from nose_views import CENTRES
from surface import smooth,normalize
from verify import require

CONFIG=Path(__file__).with_suffix('.at')
LIMITS=dict(pupil_mm=(1.75,2.57),setback_mm=(0.,.6),widen_mm=(0.,.6),
            brow_lift_mm=(0.,1.2),crease_mm=(0.,.16),lower_roll_mm=(0.,.35))
CHART=np.array([.8,.125])
FLAT=np.array([.9,.125])


def check(cfg):
    require(set(cfg)==set(LIMITS),'V11 eye parameters')
    for key,(lo,hi) in LIMITS.items():
        require(type(cfg[key]) in (int,float) and lo<=cfg[key]<=hi,'Invalid '+key)


def gauss(y,width):
    return np.exp(-(y/width)**2)


def socket(q):
    back=q[q[:,2]<np.median(q[:,2])]
    fit,_,rank,_=np.linalg.lstsq(np.c_[2*back,np.ones(len(back))],np.sum(back*back,axis=1),rcond=None)
    center=fit[:3]
    radius=np.linalg.norm(back-center,axis=1)
    require(rank==4 and np.ptp(radius)<.002 and 12.<radius.mean()<16.,'Invalid eye sphere')
    return center,float(radius.mean())


def lid(local,ids,side,cfg):
    """Lateral canthus, upper crease and lower roll move with the two guides."""
    x,y,z=local[ids].T
    high=curve(local,UPPER[side],x)[:,1]
    low=curve(local,LOWER[side],x)[:,1]
    reach=smooth(22.,13.,abs(x))*smooth(15.,9.,abs(y))*smooth(3.1,8.3,z)
    crease=gauss(y-high-2.15,.72)*smooth(-13.,-6.,x)
    roll=gauss(y-low+1.96,1.18)
    outer=smooth(1.,11.,x)
    shape=smooth(16.,10.,abs(x))
    dx=cfg['widen_mm']*(.87*outer+.13*np.tanh(x/6.))
    dy=.133*gauss(x+2.,7.5)-.23*outer+.22*gauss(x+10.,3.)-.16*gauss(x-1.,6.)*smooth(-1.,2.,y)
    dy+=.33*gauss(x+4.,7.5)*smooth(-.7,-4.,y)
    # One continuous volume transform through both lid walls. New targets
    # close at the moving contact line, not at the original neutral height.
    dz=(cfg['lower_roll_mm']*roll-cfg['crease_mm']*crease+.11*gauss(y-high-.75,.8)
        -.09*gauss(y-low+3.8,1.1))*shape*smooth(12.6,15.8,z)
    dz-=.075*gauss(x+11.,2.4)*gauss(y+.9,2.3)
    dz-=.20*outer*shape
    return np.c_[dx,dy,dz]*reach[:,None]


def tint(color,local,ids,side):
    x,y,z=local[ids].T
    top=curve(local,UPPER[side],x)[:,1]
    low=curve(local,LOWER[side],x)[:,1]
    region=smooth(16.,10.,abs(x))*smooth(12.,7.,abs(y))*smooth(4.,9.,z)
    medial=region*gauss(x+11.,2.3)*gauss(y+1.,2.50)
    under=region*gauss(y-low+.20,.75)
    rim=region*gauss(y-top+.18,.64)
    crease=region*gauss(y-top-2.15,.64)*smooth(-13.,-6.,x)
    valley=region*gauss(y-low+3.9,1.28)
    # Keep the tear duct warm and slightly translucent, with a darker
    # transition into the junction at the inner canthus.
    color[ids]*=1.+medial[:,None]*[.07,-.17,-.11]+under[:,None]*[.012,-.12,-.085]
    color[ids]*=1.-(.22*rim+.18*crease+.06*valley)[:,None]
    color[ids]*=1.+(.105*region*gauss(y-low+1.82,1.0))[:,None]


def adjust_lashes(local,ids,side,color):
    """Two 6-station lash beds, plus the existing 85-pair wet margin."""
    require(len(ids)==2042 and np.all(np.diff(ids)==1),'Broken accessory layout')
    displacement=np.zeros_like(local)
    for upper,rows in ((True,ids[:1272]),(False,ids[1272:1872])):
        pair=rows.reshape(-1,6,2)
        strand=np.arange(len(pair))[:,None]
        phase=np.linspace(0.,1.,6)[None,:]
        taper=np.sin((strand+.5)*np.pi/len(pair))
        line=local[pair].mean(axis=2)
        roots=line[:,0,:]
        direction=1. if upper else -1.
        width=(1.08 if upper else .78)*(1.+.19*np.sin(strand*1.13))
        offset=local[pair]-line[:,:,None,:]
        scale=(.91+.17*np.cos(3.22*strand))*(1.05 if upper else .74)
        target=roots[:,None,:]+(line-roots[:,None,:])*scale[:,:,None]
        target[:,:,2]+=.09 if upper else -.08
        target[:,:,0]+=(.32*np.sin(strand*1.72)+.16*np.cos(strand*.395))*phase
        target[:,:,1]+=direction*(.32*taper*phase**2+.09*np.sin(strand*1.75)*phase)
        target[:,:,1]+=.10 if upper else -.17
        displacement[pair]=target[:,:,None,:]+offset*width[:,:,None,None]-local[pair]
        strength=(.011 if upper else .030)+.013*phase+.005*(.5+.5*np.sin(strand*1.98))
        color[pair]=strength[:,:,None,None]*np.array([1.,.74,.62])
    tear=ids[1872:].reshape(-1,2)
    # Curved, uneven lower meniscus. The two edges have distinct tint and
    # normals. Both remain attached to the original skinned lower lid.
    x=local[tear,0].mean(1)
    t=gauss(x+8.,3.4)
    size=.019+.042*t+.011*np.sin(1.36*x)
    displacement[tear,2]=-.20+np.array([-.01,.013])
    displacement[tear,1]=(.095+.027*t)[:,None]+size[:,None]*[-1.,1.]
    color[tear[:,0]]=[.278,.135,.095]
    color[tear[:,1]]=[.351,.200,.157]
    return displacement


def bake(blob:bytes,actor:str,*,config=None,planar=False):
    require(actor in ('f1','m1'),'Expected a V10 adult')
    cfg=config if config is not None else read_json(CONFIG)[actor]
    check(cfg)
    doc,buf=parse(blob)
    mesh=doc['meshes'][0]
    pr=mesh['primitives'][0]
    targets=pr['targets']
    require(doc['nodes'][0]['name']==actor and doc['materials'][0]['extras']['age_eye_optics_v1'] is True and
            mesh['extras']['targetNames'][:len(NAMES)]==list(NAMES),'Expected V10 eye registration')
    attrs=pr['attributes']
    read=lambda index:channel(doc,buf,index).astype(float)
    origin=np.array(CENTRES[actor])*1000.
    p=read(attrs['POSITION'])*1000.-origin
    f=channel(doc,buf,pr['indices']).reshape(-1,3)
    n=read(attrs['NORMAL'])
    uv=read(attrs['TEXCOORD_0'])
    rgb=read(attrs['COLOR_0'])
    eye=np.all(abs(uv-[.70,.045])<.031,axis=1)
    require(eye.sum()==7168,'Expected V10 globe')
    low=uv[f].min(1)
    high=uv[f].max(1)
    for chart in (CHART,FLAT):
        require(not ((low<chart+.031).all(1)&(high>chart-.031).all(1)).any(),'Reserved V11 ocular UV tile')
    require(not ((low<[.987,.131]).all(1)&(high>[.940,.115]).all(1)).any(),'Reserved V11 lash tile')
    head,unique,weld=surface_component(p,f,520)
    detail=(~head)&~eye&(abs(uv[:,0]-.795)<.001)&(abs(uv[:,1]-.045)<.001)&(p[:,1]<46.)
    require(detail.sum()==4084,'Invalid eye detail count')
    neutral=np.zeros_like(p)
    film=np.zeros(len(p),bool)
    lashes=np.zeros(len(p),bool)
    controls=[]
    stats=dict(controls=cfg,planar=planar,globes={},detail=int(detail.sum()))
    for side in (-1,1):
        ball=eye&(side*p[:,0]>0.)
        c,r=socket(p[ball])
        ax=np.array([side,1.,1.])
        local=(p-c)*ax
        x,y,z=local.T
        ids=np.flatnonzero((head|detail)&(abs(x)<22.)&(abs(y)<15.)&(z>3.1))
        brow=(~head)&(~detail)&(~eye)&(side*p[:,0]>0.)&(abs(p[:,0])<65.)&(p[:,1]>46.)&(p[:,1]<65.)&(p[:,2]>-42.)
        band=(head|brow)*smooth(31.,22.,abs(x))*smooth(4.9,13.,y)*smooth(34.,20.,y)*smooth(-15.,3.,z)
        neutral[:,1]+=cfg['brow_lift_mm']*band
        # The bristles rest on a historical 90 by 7 support ribbon.
        # Match its two exposed margins to the skin underneath.
        bed=np.flatnonzero(brow)[:630]
        require(len(bed)==630,'Invalid V10 eyebrow bed')
        skin=np.flatnonzero(head&(abs(x)<34.)&(y>6.)&(y<36.)&(z>-18.))
        _,near=cKDTree(p[skin]).query(p[bed],k=4)
        t=np.repeat(np.linspace(0.,1.,90),7)
        edge=np.tile(abs(np.linspace(-1.,1.,7)),90)
        alpha=(1.-.96*edge**1.68)*smooth(0.,.14,t)*smooth(1.,.82,t)
        rgb[brow]*=[.80,.79,.76]
        rgb[bed]=rgb[bed]*alpha[:,None]+rgb[skin[near]].mean(1)*(1.-alpha[:,None])
        uv[np.flatnonzero(brow)[630:]]=[.978,.125]
        tint(rgb,local,ids[head[ids]],side)
        accessory=np.flatnonzero(detail&(side*p[:,0]>0.))
        film[accessory[1872:]]=True
        lashes[accessory[1272:1872]]=True
        uv[accessory[:1872]]=[.947,.125]
        uv[accessory[1872:]]=[.962,.125]
        neutral+=adjust_lashes(local,accessory,side,rgb)*ax
        neutral[ball,2]-=cfg['setback_mm']
        uv[ball]=np.array(FLAT if planar else CHART)+(p[ball]-c)[:,:2]*.002
        rgb[ball]=[(r-12.)/4.,(cfg['pupil_mm']-1.75)/.82,float(side>0)]
        controls.append((c,ax,ids,side))
        stats['globes'][str(side)]=dict(radius_mm=r,center_mm=(c+[0.,0.,-cfg['setback_mm']]).tolist())
    touched=(abs(p[:,0])<67.)&(p[:,1]>17.)&(p[:,1]<76.)&(p[:,2]>-47.)
    def adjust(pos):
        out=pos+neutral
        for c,ax,ids,side in controls:
            out[ids]+=lid((pos-c)*ax,ids,side,cfg)*ax
        return out
    def shade(old,new,source):
        before=geometric(old,f,weld,unique)
        after=geometric(new,f,weld,unique)
        out=rotate(before,after,source)
        out[eye|~touched]=source[eye|~touched]
        out[lashes]=normalize(.52*out[lashes]+[0.,-.50,.62])
        out[film]=normalize(.72*out[film]+[.0,.23,.19])
        return out
    rest=adjust(p)
    normals=shade(p,rest,n)
    streams={attrs['POSITION']:((rest+origin)*.001).astype('<f4'),attrs['NORMAL']:normals.astype('<f4'),
             attrs['TEXCOORD_0']:uv.astype('<f4'),attrs['COLOR_0']:rgb.clip(0.,1.).astype('<f4')}
    for target in targets:
        d=read(target['POSITION'])*1000.
        if not d[(p[:,1]>18.)&(p[:,1]<75.)].any():
            continue
        pos=p+d
        moved=adjust(pos)
        ns=shade(pos,moved,n+read(target['NORMAL']))
        streams[target['POSITION']]=((moved-rest)*.001).astype('<f4')
        streams[target['NORMAL']]=(ns-normals).astype('<f4')
        streams[target['NORMAL']][eye|~touched]=read(target['NORMAL'])[eye|~touched]
    require(all(np.isfinite(stream).all() for stream in streams.values()),'Nonfinite V11 ocular target')
    doc['asset']['copyright']+=' AGE V11 articulated lid margin and ocular optics.'
    return repack(doc,buf,streams),stats

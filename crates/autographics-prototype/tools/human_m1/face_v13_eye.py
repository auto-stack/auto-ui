"""V13. Solve closure in the open-lid bind domain, then rotate V12 optical frames."""
from pathlib import Path
import numpy as np
from face_v12_eye import CHART,CONFIG as V12,GAZE as OLD,aim as previous,orbit,fringe

from face_v6_model import rotate,surface_component
from face_v8_eyes import UPPER,LOWER,curve
from face_v8_topology import geometric
from face_v11 import TARGETS
from face_v11_eye import gauss,socket
from mv_measure import read_json
from nose_v5_mesh import parse,channel,repack
from nose_views import CENTRES
from surface import smooth
from verify import require

CONFIG=Path(__file__).with_suffix('.at')

LIMITS=dict(focus_mm=(1100,1500),pupil_mm=(1.8,2.4),elevation_deg=(2.,4.),
            compression=(.5,.96),settle_mm=(0.,.72),smile_mm=(0.,.7),track=(0.,.07))
GAZE={**OLD,'gaze':(11.25,.94),'look_up':(4.2,7.6),'look_down':(-8.,-9.4),
      'expression_01':(1.55,.24),'jaw_open':(-1.72,-.17),'blink':(.16,1.6),
      'viseme_m':(-1.03,.41),'corner_left':(-2.23,.44),'corner_right':(2.39,.7)}

def check(cfg):
    require(set(cfg)==set(LIMITS),'Missing or unrecognized V13 eye control')
    for key,(lo,hi) in LIMITS.items():
        require(type(cfg[key]) in (int,float) and lo<=cfg[key]<=hi,'Invalid '+key)


def aim(cfg,mid,name):
    yaw,pitch=GAZE[name]
    return mid+cfg['focus_mm']*np.r_[np.tan(np.radians([yaw,pitch+cfg['elevation_deg']])),1.]



def fit(opened,closed,ids,side,cfg):
    """Associate vertices with the mobile upper/lower walls before they meet."""
    x,y,z=opened[ids].T
    top=curve(opened,UPPER[side],x)[:,1]
    bottom=curve(opened,LOWER[side],x)[:,1]
    mix=smooth(.15,.85,(y-bottom)/np.maximum(.1,top-bottom))
    envelope=smooth(14.,8.,abs(x))*smooth(13.,6.,abs(y))*smooth(5.,10.,z)
    xx=closed[ids,0]
    gap=curve(closed,UPPER[side],xx)[:,2]-curve(closed,LOWER[side],xx)[:,2]
    shift=cfg['compression']*(.5-mix)*gap*envelope
    return mix,envelope,shift


def adjust(q,ids,side,cfg,name,control):
    mix,fall,shift=control
    x,y,z=q[ids].T
    if name=='blink':
        q[ids,2]+=shift
        return
    yaw,pitch=GAZE[name]
    # Upper lid follows elevation, lower lid rises on smile.
    dy=-cfg['settle_mm']*gauss(x-2.,8.)*mix
    dy+=.15*(1.-mix)*gauss(x-5.,6.)
    dy+=(.3+.7*mix)*pitch*cfg['track']+.008*side*yaw*x
    if name=='expression_01':
        dy+=cfg['smile_mm']*(1.-1.18*mix)
    q[ids,1]+=dy*fall
    q[ids,2]+=(.23 if name!='look_down' else .39)*shift


def bake(blob:bytes,actor:str,*,config=None):
    require(actor in ('f1','m1'),'Expected F1 or M1')
    cfg=config if config is not None else read_json(CONFIG)[actor]
    check(cfg)
    old=read_json(V12)[actor]
    doc,buf=parse(blob)
    mesh=doc['meshes'][0]
    prim=mesh['primitives'][0]
    require(doc['nodes'][0]['name']==actor and doc['materials'][0]['extras']['age_eye_optics_v1'] is True
            and mesh['extras']['targetNames']==list(TARGETS) and len(prim['targets'])==len(TARGETS),
            'Expected the registered V12 rig')
    a=prim['attributes']
    read=lambda i:channel(doc,buf,i).astype(float)
    f=channel(doc,buf,prim['indices']).reshape(-1,3)
    origin=np.array(CENTRES[actor])*1000.
    p=read(a['POSITION'])*1000.-origin
    n=read(a['NORMAL'])
    uv=read(a['TEXCOORD_0'])
    rgb=read(a['COLOR_0'])
    eye=(abs(uv-CHART)<.031).all(1)
    closed=p+read(prim['targets'][TARGETS.index('blink')]['POSITION'])*1000.
    detail=(abs(uv[:,1]-.125)<.001)&(uv[:,0]>.94)&(uv[:,0]<.970)
    require(eye.sum()==7168 and detail.sum()==4084,'Unexpected eye geometry')
    head,unique,weld=surface_component(p,f,520)
    controls=[]
    touched=eye|detail
    stats=dict(controls=cfg,globes={},targets_mm={})
    for side in (-1,1):
        take=(p[:,0]*side)>0.
        ball=np.flatnonzero(eye&take)
        require(len(ball)==3584,'Asymmetric V12 globe count')
        c,r=socket(p[ball])
        ax=np.array([side,1.,1.])
        q=(p-c)*ax
        x,y,z=q.T
        skin=np.flatnonzero(head&(abs(x)<24.)&(abs(y)<17.)&(z>1.))
        touched[skin]=True
        extras=np.flatnonzero(take&detail)
        require(len(extras)==2042 and np.all(np.diff(extras)==1) and
                np.allclose(uv[extras[:1872]],[.947,.125]) and
                np.allclose(uv[extras[1872:]],[.962,.125]),'Unregistered lashes or meniscus')
        rgb[ball,1]=(cfg['pupil_mm']-1.75)/.82
        ids=np.r_[skin,extras[1872:]]
        fitting=fit(q,(closed-c)*ax,ids,side,cfg)
        controls.append((side,c,ax,ball,ids,extras,fitting))
        stats['globes'][str(side)]=dict(center_mm=c.tolist(),radius_mm=r)
    mid=np.mean([v[1] for v in controls],axis=0)

    pivot=previous(old,mid,'rest')

    def transform(pos,shade,name):
        dest=pos.copy()
        target=aim(cfg,mid,name)
        stats['targets_mm'][name]=target.tolist()
        for side,c,ax,ball,ids,extras,fitting in controls:
            q=(pos-c)*ax
            adjust(q,ids,side,cfg,name,fitting)
            fringe(q,extras,side,old,name=='blink')
            if name=='blink':
                # Compensate for the folded outer rim at full closure.
                # Keep the roots partly embedded to avoid visible detachment.
                q[extras[:1272],2]+=.35 if actor=='f1' else .65
            dest[ids]=q[ids]*ax+c
            dest[extras]=q[extras]*ax+c
            dest[ball]=c+(orbit(c,target)*orbit(c,pivot).inv()).apply(p[ball]-c)
        initial=geometric(pos,f,weld,unique)
        final=geometric(dest,f,weld,unique)
        out=shade.copy()
        moved=touched&~eye
        out[moved]=rotate(initial[moved],final[moved],shade[moved])
        for _,c,_,ball,_,extras,_ in controls:
            out[ball]=(orbit(c,target)*orbit(c,pivot).inv()).apply(n[ball])
            out[extras[:1872]]=final[extras[:1872]]
        return dest,out

    rest,normal=transform(p,n,'rest')
    streams={a['POSITION']:((rest+origin)*.001).astype('<f4'),a['NORMAL']:normal.astype('<f4'),
             a['TEXCOORD_0']:uv.astype('<f4'),a['COLOR_0']:rgb.clip(0.,1.).astype('<f4')}
    for name,target in zip(TARGETS,prim['targets']):
        d=read(target['POSITION'])
        dn=read(target['NORMAL'])
        moved,ns=transform(p+d*1000.,n+dn,name)
        d[touched]=((moved-rest)*.001)[touched]
        dn[touched]=(ns-normal)[touched]
        streams[target['POSITION']]=d.astype('<f4')
        streams[target['NORMAL']]=dn.astype('<f4')
    require(all(np.isfinite(v).all() for v in streams.values()),'Nonfinite V13 eye stream')
    doc['asset']['copyright']+=' AGE V13 contact, fixation and palpebral follow.'
    return repack(doc,buf,streams),stats

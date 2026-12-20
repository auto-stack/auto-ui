"""V14: reduce radial lid lift-off and closure gaps without changing the V13 targets."""
from pathlib import Path
import numpy as np
from face_v12_eye import CHART
from face_v13_eye import GAZE,aim,CONFIG as V13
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
LIMITS=dict(contact=(0.,.89),closure=(.3,.97),settle_mm=(0.,.55),arc_mm=(0.,.4),
            tint=(.82,1.),pupil_mm=(1.8,2.46),root_mm=(0.,.26))


def check(cfg):
    require(set(cfg)==set(LIMITS),'Unexpected V14 eye control')
    for key,(lo,hi) in LIMITS.items():
        require(type(cfg[key]) in (int,float) and lo<=cfg[key]<=hi,'Invalid '+key)


def wall(opened,ids,side):
    x,y,z=opened[ids].T
    top=curve(opened,UPPER[side],x)[:,1]
    bottom=curve(opened,LOWER[side],x)[:,1]
    upper=smooth(.1,.9,(y-bottom)/np.maximum(.1,top-bottom))
    env=smooth(13.,8.,abs(x))*smooth(14.,5.,abs(y))*smooth(5.,10.,z)
    return upper,env


def solve(q,r,ids,side,cfg,name,control):
    """Lids keep an outer-wall thickness; the globe itself never shrinks."""
    upper,fall=control
    x=q[ids,0]
    u=curve(q,UPPER[side],x)
    l=curve(q,LOWER[side],x)
    edge=u*upper[:,None]+l*(1.-upper[:,None])
    # Limit the high point of the upper lid and follow the rotating cornea.
    yaw,pitch=GAZE[name]
    dy=-cfg['settle_mm']*upper*gauss(x-1.,8.)
    dy+=cfg['arc_mm']*gauss(x+4.-.21*yaw*side,5.)*upper
    if name=='blink':
        dy=cfg['closure']*(.5-upper)*np.maximum(u[:,1]-l[:,1]-.04,0.)
    y=edge[:,1]+dy
    ideal=np.sqrt(np.maximum(0.,(r+1.04)**2-x*x-y*y))
    residual=np.maximum(0.,edge[:,2]-ideal)
    # Closing walls share a single radial target. Preserve their relative
    # depth at intermediate weights, preventing an upper/lower inversion.
    dz=-cfg['contact']*.95*np.tanh(residual/.95)
    if name=='blink':
        dz=cfg['closure']*(.5-upper)*(u[:,2]-l[:,2])
    q[ids,1]+=fall*dy
    q[ids,2]+=fall*dz


def anchor(q,old,extras,side,cfg):
    """Move the whole ribbon with its own root rather than sliding each point."""
    for rows,guide in [(extras[:1272],UPPER[side]),(extras[1272:1872],LOWER[side])]:
        ribbons=rows.reshape(-1,6,2)
        x=old[ribbons[:,0],0].mean(1)
        movement=curve(q,guide,x)-curve(old,guide,x)
        movement[:,2]+=cfg['root_mm']*gauss(x,9.)*(1. if guide is UPPER[side] else .35)
        q[ribbons]+=movement[:,None,None,:]

def bake(blob:bytes,actor:str,*,config=None):
    require(actor in ('f1','m1'),'Expected F1 or M1')
    cfg=config if config is not None else read_json(CONFIG)[actor]
    check(cfg)
    old=read_json(V13)[actor]
    doc,buf=parse(blob)
    mesh=doc['meshes'][0]
    prim=mesh['primitives'][0]
    require(doc['nodes'][0]['name']==actor and doc['materials'][0]['extras']['age_eye_optics_v1'] is True
            and mesh['extras']['targetNames']==list(TARGETS) and len(prim['targets'])==len(TARGETS),
            'Expected the registered V13 rig')
    a=prim['attributes']
    read=lambda i:channel(doc,buf,i).astype(float)
    f=channel(doc,buf,prim['indices']).reshape(-1,3)
    origin=np.array(CENTRES[actor])*1000.
    p=read(a['POSITION'])*1000.-origin
    n=read(a['NORMAL'])
    uv=read(a['TEXCOORD_0'])
    rgb=read(a['COLOR_0'])
    eye=(abs(uv-CHART)<.031).all(1)
    detail=(abs(uv[:,1]-.125)<.001)&(uv[:,0]>.94)&(uv[:,0]<.970)
    require(eye.sum()==7168 and detail.sum()==4084,'Unexpected eye geometry')
    head,unique,weld=surface_component(p,f,520)
    controls=[]
    touched=eye|detail
    stats=dict(controls=dict(**cfg,focus_mm=old["focus_mm"]),globes={},targets_mm={})
    for side in (-1,1):
        take=(p[:,0]*side)>0.
        ball=np.flatnonzero(eye&take)
        require(len(ball)==3584,'Asymmetric V13 globe count')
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
        fitting=wall(q,ids,side)
        rgb[extras[:1272],:3]*=cfg['tint']
        controls.append((side,c,ax,ball,ids,extras,fitting,r))
        stats['globes'][str(side)]=dict(center_mm=c.tolist(),radius_mm=r)
    mid=np.mean([v[1] for v in controls],axis=0)


    def transform(pos,shade,name):
        dest=pos.copy()
        target=aim(old,mid,name)
        stats['targets_mm'][name]=target.tolist()
        for side,c,ax,ball,ids,extras,fitting,r in controls:
            q=(pos-c)*ax
            source=q.copy()
            solve(q,r,ids,side,cfg,name,fitting)
            anchor(q,source,extras,side,cfg)
            dest[ids]=q[ids]*ax+c
            dest[extras]=q[extras]*ax+c
        initial=geometric(pos,f,weld,unique)
        final=geometric(dest,f,weld,unique)
        out=shade.copy()
        moved=touched&~eye
        out[moved]=rotate(initial[moved],final[moved],shade[moved])
        for _,c,_,ball,_,extras,_,_ in controls:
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
    doc['asset']['copyright']+=' AGE V14 lid contact and ribbon seating.'
    return repack(doc,buf,streams),stats

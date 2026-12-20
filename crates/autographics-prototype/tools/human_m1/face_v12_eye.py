"""V12 paired ocular axes, palpebral contours and moving lash beds.

Operate on the registered V11 bare actor. Keep the skin topology and all
target, joint and time rows. Local coordinates are in millimetres.
"""
from pathlib import Path
import numpy as np
from scipy.spatial.transform import Rotation

from face_v6_model import rotate,surface_component
from face_v8_eyes import UPPER,LOWER,curve
from face_v8_topology import geometric
from face_v11 import TARGETS
from face_v11_eye import CHART as PREVIOUS,gauss,socket
from mv_measure import read_json
from nose_v5_mesh import parse,channel,repack
from nose_views import CENTRES
from surface import smooth
from verify import require

CONFIG=Path(__file__).with_suffix('.at')
CHART=np.array([.04,.045])
FLAT=np.array([.12,.045])
LIMITS=dict(pupil_mm=(1.75,2.57),depth_mm=(0.,.5),focus_mm=(650,3000),
            elevation_deg=(0.,5.),medial_mm=(0.,1.),lateral_mm=(0.,1.6),
            upper_mm=(0.,.7),lower_mm=(0.,.7),corner_mm=(0.,.8),
            fold_mm=(0.,.18),compress=(0.,.48),lash_mm=(3.,5.))
# Horizontal/vertical angles of the shared virtual target, in degrees.
# The slight motion between phonemes is authored, not a tracking signal.
GAZE={'rest':(0.,0.),'jaw_open':(-1.45,-.6),'expression_01':(.84,.64),
      'gaze':(13.75,.55),'blink':(0.,1.2),'look_down':(-9.8,-11.1),
      'look_up':(5.95,8.15),'viseme_o':(-.85,-.4),'viseme_i':(.7,.45),
      'viseme_m':(-.4,-.3),'corner_left':(-1.75,.62),'corner_right':(1.65,.5),
      'upper_lip_raise':(.53,.7),'lower_lip_drop':(-.75,-.52)}


def check(cfg):
    require(set(cfg)==set(LIMITS),'Missing or unrecognized V12 eye control')
    for key,(lo,hi) in LIMITS.items():
        require(type(cfg[key]) in (int,float) and lo<=cfg[key]<=hi,'Invalid '+key)


def aim(cfg,mid,name):
    yaw,pitch=GAZE[name]
    return mid+cfg['focus_mm']*np.r_[np.tan(np.radians([yaw,pitch+cfg['elevation_deg']])),1.]


def orbit(c,target):
    x,y,z=target-c
    return Rotation.from_euler('xy',[-np.arctan2(y,np.hypot(x,z)),np.arctan2(x,z)])


def lid(q,ids,side,cfg,name):
    """Continuous map of both mobile lid walls, including the tear strip."""
    x,y,z=q[ids].T
    top=curve(q,UPPER[side],x)[:,1]
    bottom=curve(q,LOWER[side],x)[:,1]
    gain=smooth(23.,13.,abs(x))*smooth(16.,8.,abs(y))*smooth(3.,8.,z)
    interior=smooth(15.,9.,abs(x))
    upper=smooth(-2.1,2.1,y-.094*x)
    medial=smooth(-.7,-10.,x)
    outer=smooth(.8,11.8,x)
    dx=cfg['lateral_mm']*outer-cfg['medial_mm']*medial
    # Shape an upper apex just medial to centre, a shallow lower arc
    # below the cornea and a narrower temporal corner.
    high=.04*gauss(x+2.6,5.5)-cfg['upper_mm']*gauss(x-6.9,5.4)
    low=-cfg['lower_mm']*gauss(x+4.,5.3)+.43*gauss(x-3.9,6.4)
    dy=upper*high+(1.-upper)*low+cfg['corner_mm']*outer-.32*medial
    dy+=.46*gauss(x-8.95,3.75)*smooth(1.,-2.6,y)
    yaw,pitch=GAZE[name]
    if name=='blink':
        # Preserve the small positive gap at contact and shape the seam
        # as one continuous arc instead of moving its two lips separately.
        dy=-.51*gauss(x+.9,7.6)+.11*gauss(x-7.,3.)-.13*medial
    else:
        # Existing vertical targets already carry a coarse blink fraction.
        # Bring the other targets and horizontal gaze along their arcs.
        follow=.034 if name in ('look_up','look_down') else .115
        dy+=interior*((.32+.68*upper)*pitch*follow+.009*side*yaw*x/6.)
        dx+=interior*.021*side*yaw
    fold=gauss(y-top-2.01,.77)*smooth(-12.,-4.,x)
    roll=gauss(y-bottom+1.57,1.13)
    dz=(.063*roll-cfg['fold_mm']*fold-.041*gauss(y-bottom+3.36,1.02))*interior
    # Reduce the sagittal disparity of the inherited inner and outer
    # wall at contact. Apply to a band only to preserve the orbital cup.
    envelope=14.97-.026*x*x-.082*x
    dz+=cfg['compress']*(envelope-z)*gauss(z-envelope,3.15)*interior
    return np.c_[dx,dy,dz]*gain[:,None]


def fringe(q,ids,side,cfg,closed):
    """Re-anchor two rows of six-station tapered ribbons to each mobile lid.

    Each fibre has an ordered root and tip. As the upper lid descends
    it turns its fan towards the cheek, in front of the lower lash bed.
    """
    for upper,rows in ((True,ids[:1272]),(False,ids[1272:1872])):
        grid=rows.reshape(-1,6,2)
        n=len(grid)
        strand=np.arange(n)
        seed=strand*2.398+side
        t=(strand+.5+.13*np.sin(seed)+.095*np.cos(1.13*seed))/n
        guide=UPPER[side] if upper else LOWER[side]
        lo,hi=q[guide[0],0],q[guide[-1],0]
        x=(lo+1.93)*(1.-t)+(hi-1.25)*t
        root=curve(q,guide,x)
        root[:,1]+=.095 if upper else -.29
        root[:,2]+=1.08 if upper else .64
        if upper and closed:
            root[:,2]=np.maximum(root[:,2],curve(q,LOWER[side],x)[:,2]+.74)
        phase=np.linspace(0.,1.,6)[None,:]
        taper=.34+.66*np.sin(np.pi*t*.86)
        reach=(cfg['lash_mm'] if upper else 1.74)*taper*(.89+.12*np.sin(seed)+.17*np.cos(4.72*seed))
        length=phase*reach[:,None]
        spread=-.25+.83*t+.037*np.sin(7.*np.pi*t)+(.022 if upper else .133)*np.cos(seed)
        slope=(.052*np.sin(seed*1.53)+.023*np.cos(seed*.38))[:,None]
        if upper:
            slope+=-.11
            curl=slope+.64*phase
            if closed:
                curl-=.36+.54*phase
        else:
            curl=slope-.83+.16*phase
        path=np.stack([spread[:,None]*length,curl*length,length*(1.-.125*phase)],2)
        if upper:
            # Carry the tips in front of the overhanging tarsal fold.
            path[:,:,2]+=smooth(.20,.35,cfg['compress'])*gauss(x[:,None]-5.8,8.3)*.79*length
        width=(.066 if upper else .036)*(.11+.89*(1.-phase)**.78)*(.9+.1*np.cos(seed))[:,None]
        # Mirror edge order with the socket. Interleave two upper rows
        # with opposed winding to show both sides of the turning fan.
        width*=side
        if upper:
            width[1::3]*=-1.
        q[grid]=(root[:,None,:]+path)[:,:,None,:]+width[:,:,None,None]*np.array([[-1.,.34,0.],[1.,-.34,0.]])


def pigment(rgb,q,skin,detail,side):
    x,y,z=q[skin].T
    reach=smooth(16.,9.,abs(x))*smooth(12.,8.,abs(y))*smooth(6.,11.,z)
    upper=curve(q,UPPER[side],x)[:,1]
    lower=curve(q,LOWER[side],x)[:,1]
    shadow=.24*gauss(y-upper-2.22,.75)+.22*gauss(y-upper-.4,.56)
    shadow+=.11*gauss(y-lower+3.40,1.2)-.065*gauss(y-lower+1.55,1.0)
    rgb[skin]*=1.-(reach*shadow)[:,None]
    rgb[detail[:1272]]*=[.78,.76,.73]
    rgb[detail[1272:1872]]*=[1.56,1.54,1.52]
    rgb[detail[1872:]]*=[.83,.84,.86]


def bake(blob:bytes,actor:str,*,config=None,planar=False):
    require(actor in ('f1','m1'),'Expected F1 or M1')
    cfg=config if config is not None else read_json(CONFIG)[actor]
    check(cfg)
    doc,buf=parse(blob)
    mesh=doc['meshes'][0]
    prim=mesh['primitives'][0]
    require(doc['nodes'][0]['name']==actor and doc['materials'][0]['extras']['age_eye_optics_v1'] is True
            and mesh['extras']['targetNames']==list(TARGETS) and len(prim['targets'])==len(TARGETS),
            'Expected the registered V11 rig')
    a=prim['attributes']
    read=lambda i:channel(doc,buf,i).astype(float)
    f=channel(doc,buf,prim['indices']).reshape(-1,3)
    origin=np.array(CENTRES[actor])*1000.
    p=read(a['POSITION'])*1000.-origin
    n=read(a['NORMAL'])
    uv=read(a['TEXCOORD_0'])
    rgb=read(a['COLOR_0'])
    low,high=uv[f].min(1),uv[f].max(1)
    for tile in CHART,FLAT:
        require(not ((low<tile+.031).all(1)&(high>tile-.031).all(1)).any(),'Reserved V12 corneal tile')
    eye=(abs(uv-PREVIOUS)<.031).all(1)
    detail=(abs(uv[:,1]-.125)<.001)&(uv[:,0]>.94)&(uv[:,0]<.970)
    require(eye.sum()==7168 and detail.sum()==4084,'Unexpected eye geometry')
    head,unique,weld=surface_component(p,f,520)
    controls=[]
    touched=eye|detail
    stats=dict(controls=cfg,planar=planar,globes={},targets_mm={})
    for side in (-1,1):
        take=(p[:,0]*side)>0.
        ball=np.flatnonzero(eye&take)
        require(len(ball)==3584,'Asymmetric V11 globe count')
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
        pigment(rgb,q,skin,extras,side)
        uv[ball]=(FLAT if planar else CHART)+(p[ball]-c)[:,:2]*.002
        rgb[ball]=[(r-12.)/4.,(cfg['pupil_mm']-1.75)/.82,float(side>0)]
        centre=c-[0.,0.,cfg['depth_mm']]
        controls.append((side,centre,c,ax,ball,np.r_[skin,extras[1872:]],extras))
        stats['globes'][str(side)]=dict(center_mm=centre.tolist(),radius_mm=r)
    mid=np.mean([v[1] for v in controls],axis=0)

    def transform(pos,shade,name):
        dest=pos.copy()
        target=aim(cfg,mid,name)
        stats['targets_mm'][name]=target.tolist()
        for side,centre,c,ax,ball,ids,extras in controls:
            q=(pos-c)*ax
            q[ids]+=lid(q,ids,side,cfg,name)
            fringe(q,extras,side,cfg,name=='blink')
            dest[ids]=q[ids]*ax+c
            dest[extras]=q[extras]*ax+c
            dest[ball]=centre+orbit(centre,target).apply(p[ball]-c)
        initial=geometric(pos,f,weld,unique)
        final=geometric(dest,f,weld,unique)
        out=shade.copy()
        moved=touched&~eye
        out[moved]=rotate(initial[moved],final[moved],shade[moved])
        for _,centre,_,_,ball,_,extras in controls:
            out[ball]=orbit(centre,target).apply(n[ball])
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
    require(all(np.isfinite(v).all() for v in streams.values()),'Nonfinite V12 eye stream')
    doc['asset']['copyright']+=' AGE V12 binocular fixation, lid and lash motion.'
    return repack(doc,buf,streams),stats

"""Continuous lower-jaw, lip and cheek action with dynamic eyelid relief."""
from pathlib import Path
import numpy as np
from scipy.spatial import cKDTree

from face_v158_oral import (area_vector,rotate,surface_component,geometric,readback,TARGETS,
    LOWER,UPPER,apply,bell,curve,follow_lashes,masks,socket,lip_frame,dental_parts,
    read_json,channel,parse,repack,normalize,smooth,require)

SPEC=Path(__file__).with_suffix('.at')
BOUNDS=dict(seat_mm=1.3,lower_ratio=1.,hinge_deg=3.,cushion=1.,spread=1.,fold=1.,cheek=1.,squint=1.)


def config_for(k,config=None):
    require(k in ('f1','m1'),'Unexpected adult actor')
    cfg=read_json(SPEC)[k] if config is None else config
    require(isinstance(cfg,dict) and set(cfg)==set(BOUNDS) and
            all(type(cfg[n]) in (int,float) and 0.<=cfg[n]<=v for n,v in BOUNDS.items()),
            'Invalid facial response')
    return cfg


def couple(weights):
    """Allocate a shared upper-lid stroke to deliberate blinks and squints."""
    a=np.array(weights,float,copy=True)
    require(a.ndim in (1,2) and a.shape[-1]==len(TARGETS) and np.isfinite(a).all()
            and np.all((a>=0.)&(a<=1.)),'Invalid expression weights')
    # The lid already travels during these actions. Budget each eye for
    # the more active side and allow deliberate gaze as a separate channel.
    ocular=a[...,1]+a[...,0]+np.maximum(a[...,9],a[...,10])+a[...,7]
    a[...,3]=np.minimum(a[...,3],np.maximum(0.,1.-ocular))
    return a


def twist_lower(q,lower,angle_deg):
    """Preserve the lower arch as a rigid unit, pitch around its moving centre."""
    result=np.zeros_like(q)
    theta=np.deg2rad(angle_deg)
    c,s=np.cos(theta),np.sin(theta)
    y,z=(q[lower,1:]-q[lower,1:].mean(0)).T
    result[lower,1]=(c-1.)*y-s*z
    result[lower,2]=s*y+(c-1.)*z
    return result


def activation(p,motion,side):
    corner=435 if side<0 else 7803
    dx,dy,dz=motion[corner]
    return np.clip((dy+.27*side*dx-.10*dz)/5.75,0.,1.12)


def cheek_field(p,d,skin,cfg):
    """Tie malar support, the nasal crease and the mouth corner to one pull."""
    x,y,z=p.T
    a=abs(x)
    u=y-p[520,1]
    drive=np.where(x<0.,activation(p,d,-1),activation(p,d,1))
    w=drive*skin*smooth(-50.,-28.,z)*smooth(63.,48.,a)*smooth(8.,17.,a)
    w*=smooth(-12.,-3.,u)*smooth(57.,44.,u)
    # The nasolabial groove follows an arcing path outward as it descends.
    t=np.clip((u+4.)/28.,0.,1.)
    ridge=24.8-11.6*t+2.7*np.sin(np.pi*t)
    arc=bell(u-9.,14.)*smooth(2.,9.,u)
    furrow=bell(a-ridge,2.0)*arc
    roll=bell(a-ridge-4.,4.2)*arc
    pad=bell(a-33.,13.8)*bell(u-29.,19.)
    corner=bell(a-24.,8.)*bell(u-1.,8.)
    dx=np.tanh(x/9.)*(.76*pad+.25*corner-.10*furrow)
    dy=1.02*pad+.24*roll+.25*corner
    dz=.99*pad-.32*furrow+.26*roll-.29*corner
    return (cfg['cheek']*w[:,None])*np.column_stack([dx,dy,dz])


def oral_field(p,m,skin,dental,enamel,cfg,i):
    x,a,u,w=lip_frame(p,skin)
    q=p+m[i]
    lower=1.-smooth(-10.,-2.,m[0,:,1])
    left,right=[activation(p,m[i],s) for s in (-1,1)]
    pull=left+(right-left)*smooth(-8.,8.,x)
    gape=float(np.clip((m[i,468,1]-m[i,493,1])/14.,0.,1.))
    # Volume rolls inward on the stretching upper lip. The lower pad
    # drops near the centre; preserve support at either commissure.
    stretch=cfg['spread']*pull
    dx=.65*np.tanh(x/8.)*stretch*bell(a-15.,9.)
    dy=stretch*((1.-lower)*(.43*bell(a,9.)+.29*bell(a-13.,5.))
                -lower*(.51*bell(a,10.)-.16*bell(a-14.,4.)))
    dy+=cfg['spread']*gape*lower*.25*bell(a-10.,5.)
    dz=stretch*(-.48*(1.-lower)*bell(u-3.,3.4)+.24*lower*bell(u+5.,3.6))
    move=w[:,None]*np.column_stack([dx,dy,dz])
    # Evaluate a smooth proximity envelope near the inner vermilion.
    # Use actual posed enamel vertices for a clearance cue. The separate
    # triangle contact test is still required after float32 packing.
    inner=skin*smooth(24.,14.,a)*smooth(11.,5.,abs(u))
    inner*=smooth(3.4,.0,p[:,2]-p[520,2]+.014*x*x)
    ids=np.flatnonzero(inner>0.)
    posed=q+move+dental
    # An arch remains a collision surface even if its seating offset is zero.
    gap=cKDTree(posed[enamel]).query(posed[ids])[0]
    settle=.44*smooth(1.45,3.8,gap)*np.minimum(1.,pull[ids]+.65*gape)
    push=.32*smooth(1.64,.56,gap)
    move[ids,2]+=cfg['cushion']*inner[ids]*(push-settle)
    return move


def lid_field(p,d,skin,uv,cfg,i):
    """Drive paired folds in local rim coordinates. Never move the eyeball."""
    eye,detail=masks(uv)
    out=np.zeros_like(p)
    summary={}
    for side in (-1,1):
        c,_=socket(p[eye&(p[:,0]*side>0.)])
        axis=[side,1.,1.]
        q=(p+d-c)*axis
        before=q.copy()
        local=np.flatnonzero(skin&(abs(q[:,0])<22.)&(abs(q[:,1])<15.)&(q[:,2]>1.))
        extra=np.flatnonzero(detail&(p[:,0]*side>0.))
        require(len(extra)==2042,'Unregistered ocular ribbons')
        ids=np.r_[local,extra[1872:]]
        x,y,z=q[ids].T
        top,bottom=[curve(q,rows[side],x)[:,1] for rows in (UPPER,LOWER)]
        a=y-top
        b=bottom-y
        smile=activation(p,d,side)
        down=max(0.,float(-d[UPPER[side],1].mean()))/3.
        envelope=smooth(19.,12.,abs(x))*smooth(13.,8.,abs(y))*smooth(4.,9.,z)
        band=bell(x-1.,10.8)
        line=a-3.4+.11*x
        upper=(.16*bell(line+1.36,1.06)-.26*bell(line,.88)+.09*bell(line-1.4,1.24))
        upper*=smooth(.7,2.2,a)*smooth(8.,4.,a)*band
        line=b-4.3+.06*x
        lower=(.25*bell(line+1.5,1.56)-.23*bell(line,.91)+.10*bell(line-1.7,1.75))
        lower*=smooth(.6,2.1,b)*smooth(9.,4.,b)*bell(x-3.,9.)
        fan=bell(x-13.,4.4)*(bell(y+1.5+.26*(x-10.),.8)+.62*bell(y+.06*(x-10.),.86))
        folds=cfg['fold']*envelope*((.82*smile+.36*down+.16*(i==5))*upper
                                     +smile*(lower-.16*fan))
        lift=cfg['squint']*smile*envelope*bell(x-5.,7.)*.24*bell(b-1.4,3.4)
        apply(q,ids,(np.zeros_like(x),lift,folds))
        follow_lashes(q,before,local,side,extra[:1872])
        out+=(q-before)*axis
        summary[str(side)]=dict(pull=float(smile),fold_max_mm=float(np.max(abs(folds))),
                                 lower_lift_mm=float(lift.max()))
    require(not out[eye].any(),'Corneal drift')
    return out,summary


def bake(blob,k,config=None):
    cfg=config_for(k,config)
    doc,buf=parse(blob)
    pr=doc['meshes'][0]['primitives'][0]
    attr=pr['attributes']
    def read(idx):
        return channel(doc,buf,idx)
    uv=read(attr['TEXCOORD_0'])
    p,m,f,_=readback(blob,k,names=TARGETS)
    dental,parts=dental_parts(p,f,uv)
    bottom=np.concatenate(parts[6:])
    skin,unique,weld=surface_component(p,f,520)
    eye,detail=masks(uv)
    seat=np.zeros_like(p)
    seat[dental,2]=cfg['seat_mm']
    seat[bottom,2]*=cfg['lower_ratio']
    pos=read(attr['POSITION'])
    rest=(pos.astype(float)+seat*.001).astype('<f4')
    normal=read(attr['NORMAL']).astype(float)
    patch={attr['POSITION']:rest}
    logs={}
    for i,(tag,target) in enumerate(zip(TARGETS,pr['targets'])):
        if i in (2,3,8):
            continue
        ip,inn=target['POSITION'],target['NORMAL']
        motion=cheek_field(p,m[i],skin,cfg)
        if i in (0,1,6,7,9,10,11,12):
            jaw=np.clip(-m[i,bottom,1].mean()/10.,0.,1.1)
            twist=twist_lower(p+m[i],bottom,cfg['hinge_deg']*jaw)
            motion+=twist
            motion+=oral_field(p,m,skin,seat+twist,dental,cfg,i)
        info={}
        if i in (0,1,4,5,7,9,10):
            fold,info=lid_field(p,m[i]+motion,skin,uv,cfg,i)
            motion+=fold
        moved=(read(ip).astype(float)+.001*motion).astype('<f4')
        actual=(moved.astype(float)-read(ip))*1000.
        q=p+m[i]
        tris=f[np.any((actual!=0.)[f],axis=(1,2))]
        if not len(tris):
            continue
        a,b=[area_vector(x,tris) for x in (q,q+actual)]
        ratio=np.linalg.norm(b,axis=1)/np.linalg.norm(a,axis=1)
        flips=int(((a*b).sum(1)<=0.).sum())
        require(not flips and ratio.min()>.47 and ratio.max()<1.75,
                'Unsafe '+tag+' '+str((flips,ratio.min(),ratio.max())))
        n0,n1=[geometric(x,f,weld,unique) for x in (q,q+actual)]
        dn=read(inn).copy()
        active=(skin|dental|detail)&(np.linalg.norm(n1-n0,axis=1)>1.e-7)
        dn[active]=rotate(n0[active],n1[active],normalize(normal[active]+dn[active]))-normal[active]
        require(not actual[eye].any() and np.isfinite(dn).all(),'Unsafe expression')
        patch[ip],patch[inn]=moved,dn
        logs[tag]=dict(min_ratio=float(ratio.min()),max_ratio=float(ratio.max()),eyes=info,
                       max_mm=float(np.linalg.norm(actual,axis=1).max()))
    require(np.array_equal(rest[~dental],pos[~dental]),'Neutral skin drift')
    doc['asset']['copyright']+=' AGE V15.9 coupled labial and eyelid motion.'
    return repack(doc,buf,patch),dict(controls=cfg,targets=logs)

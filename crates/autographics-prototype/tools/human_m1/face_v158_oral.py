"""AGE V15.8 registered labial tissue, dental arch and coupled eyelid motion in model mm."""
from pathlib import Path
import numpy as np
from scipy.sparse import coo_matrix
from scipy.sparse.csgraph import connected_components

from face_v6_finish import area_vector
from face_v6_model import rotate,surface_component
from face_v8_topology import geometric
from face_v10_check import readback
from face_v11 import TARGETS
from face_v156_lid import (LOWER,UPPER,apply,bell,curve,follow_lashes,masks,profile,socket)
from mv_measure import read_json
from nose_v5_mesh import channel,parse,repack
from surface import normalize,smooth
from verify import require

SPEC=Path(__file__).with_suffix('.at')
FIELDS={'geometry':{'lip','arch','asymmetry','opening','smile','lids'},
        'color':{'enamel','lip','variation'}}


def config_for(k,kind,config):
    require(k in ('f1','m1'),'Expected adult head')
    cfg=read_json(SPEC)[k][kind] if config is None else config
    require(isinstance(cfg,dict) and set(cfg)==FIELDS[kind] and
            all(type(w) in (float,int) and 0.<=w<=1. for w in cfg.values()),'Invalid oral controls')
    return cfg


def dental_parts(p,f,uv):
    """Resolve all twelve closed tooth shells, including the lower incisors."""
    dental=(abs(uv[:,0]-.895)<.018)&(abs(uv[:,1]-.045)<.018)
    require(dental.sum()==3564,'Unregistered dental UV islands')
    tri=f[dental[f].all(1)]
    a,b=tri.ravel(),np.roll(tri,1,axis=1).ravel()
    graph=coo_matrix((np.ones(len(a),np.uint8),(a,b)),shape=(len(p),len(p)))
    _,labels=connected_components(graph,directed=False)
    parts=[np.flatnonzero(labels==cc) for cc in np.unique(labels[dental])]
    require(sorted(map(len,parts))==[202]*6+[392]*6,'Unexpected dentition')
    parts.sort(key=lambda ids:(-len(ids),p[ids,0].mean()))
    return dental,parts


def teeth(p,parts,cfg):
    """Rebalance incisor widths in continuous arch coordinates, without opening hard seams."""
    offset=np.zeros_like(p)
    widths=[]
    w=cfg['arch']
    for i,ids in enumerate(parts):
        top=i<6
        j=i%6
        side=1. if j>=3 else -1.
        order=j-3 if j>=3 else 2-j
        x,y,z=p[ids].T
        a=x*side
        u=(a-a.min())/np.ptp(a)
        h=(y-y.min())/np.ptp(y)
        edge=1.-h if top else h
        # Wider maxillary central incisors, shorter laterals. Compress the
        # rounded distal edge toward the tip; retain the paired contact wall.
        bounds=[0.,1.26,.45,0.] if top else [0.,-.16,-.22,0.]
        dc=bounds[order]*(1.-u)+bounds[order+1]*u
        incisal=smooth(.58,.98,edge)
        rounding=(.10+.14*order)*smooth(.65,1.,u)+.06*smooth(.34,.0,u)
        slope=([.06,-.04,-.11,.025,.09,-.07] if top else [-.07,.08,.02,-.06,.04,.03])[j]
        level=[.19,.86,.36] if top else [.22,.12,.23]
        relief=cfg['asymmetry']*slope*(.32+u)
        dx=side*(dc+.05*(.5-u)*incisal)
        dy=((1. if top else -1.)*(level[order]+rounding*incisal)+relief)*smooth(.04,.78,edge)
        dz=-dc*.024*a + incisal*(.21*bell(u-.47,.38)-.065*order)+relief*.8
        offset[ids]=w*np.column_stack([dx,dy,dz])
        widths.append([float(np.ptp(x)),float(np.ptp(x+w*dx))])
    return offset,widths


def lip_frame(p,skin):
    x,y,z=p.T
    a=abs(x)
    u=y-p[520,1]
    # One continuous oral chart through both banks of the closed seam.
    front=smooth(-3.,1.9,z-p[520,2]+.014*x*x)
    support=skin*front*smooth(28.,18.,a)*smooth(13.,7.,abs(u))
    return x,a,u,support


def labial_shape(p,skin,cfg):
    x,a,u,w=lip_frame(p,skin)
    cupid=.26*bell(a,4.)-.54*bell(a-5.2,3.25)+.28*bell(a-12.,4.)
    mid=.34*bell(a-7.,4.2)-.24*bell(a,3.1)
    # Smooth paired pads under the lower vermilion and a smaller median
    # tubercle. Grade the profile through both folds to retain separation.
    dx=x*.026*bell(u,7.)
    dy=cupid*bell(u-5.,3.4)+mid*bell(u,.98)+.52*bell(a-8.,7.)*bell(u+7.1,3.9)
    dy+=.13*np.tanh(x/7.)*bell(u-1.,5.)*cfg['asymmetry']
    dz=(.51*bell(a-5.,5.3)*bell(u+4.,2.65)+.28*bell(a,4.)*bell(u-2.,2.35)
        -.27*bell(a-7.,4.)*bell(u-5.,2.3)-.22*bell(a,9.)*bell(u+10.,2.75))
    return cfg['lip']*w[:,None]*np.column_stack([dx,dy,dz])


def labial_motion(p,m,skin,cfg,i):
    x,a,u,w=lip_frame(p,skin)
    top=smooth(-10.,-2.,m[0,:,1])
    if i==1:
        # Arc the exposed opening; raise the sides of the lower bank as
        # the cheeks rise. Retain a slight imbalance between commissures.
        dx=.18*np.tanh(x/9.)*bell(u,5.)
        dy=(-.28*bell(a,6.)+.37*bell(a-9.,5.2))*top
        dy+=(1.-top)*(.12+.62*bell(a-11.,5.4))
        dy+=cfg['asymmetry']*.29*np.tanh(x/9.)
        dz=.22*(1.-top)*bell(a-7.,6.)*bell(u+4.,4.)
        return cfg['smile']*w[:,None]*np.column_stack([dx,dy,dz])
    # Round the exposed lower lip when the jaw opens, particularly the
    # transition between the descending lip and anchored corner.
    dy=(1.-top)*(.88*bell(a-13.,5.)-.48*bell(a,6.))
    dz=.64*(1.-top)*bell(u+4.,4.8)*bell(a,14.)
    return cfg['opening']*w[:,None]*np.column_stack([.36*np.tanh(x/12.),dy,dz])


def lid_fields(p,ds,skin,uv,cfg,i):
    """Follow smile and unilateral pulls without applying the same squint twice."""
    eye,detail=masks(uv)
    src=p+ds
    out=np.zeros_like(src)
    diagnostics={}
    for side,corner in [(-1,435),(1,7803)]:
        center,_=socket(p[(p[:,0]*side>0.)&eye])
        axis=[side,1.,1.]
        q=(src-center)*axis
        before=q.copy()
        x,y,z=q.T
        local=np.flatnonzero(skin&(abs(x)<19.)&(abs(y)<16.)&(z>1.))
        extra=np.flatnonzero(detail&(p[:,0]*side>0.))
        require(len(extra)==2042,'Missing eyelid ribbons')
        ids=np.r_[local,extra[1872:]]
        x,y,z=q[ids].T
        upper,lower=[curve(q,rows[side],x)[:,1] for rows in (UPPER,LOWER)]
        top=smooth(.11,.89,(y-lower)/np.maximum(.38,upper-lower))
        rim=(y-upper)*top+(lower-y)*(1.-top)
        protect=smooth(16.,11.,abs(x))*smooth(10.,6.,abs(y))*smooth(4.,8.,z)
        w=protect*smooth(8.,.6,abs(rim))*smooth(.6,3.,upper-lower)
        centerline=bell(x-.35,10.)
        if i==1:
            # V15.7 over-compresses the upper lid on smiles. Recover part
            # of that excursion while the outer lower rim still rises.
            strength=cfg['lids']*np.clip(ds[corner,1]/4.7,.0,1.12)
            dy=1.23*top*centerline+(1.-top)*(.22*bell(x-6.,4.2)-.18*centerline)
        elif i==0:
            strength=cfg['lids']*np.clip(-ds[493,1]/12.,0.,1.)
            dy=.16*centerline*top-.075*centerline*(1.-top)
        else:
            strength=cfg['lids']*np.clip(ds[corner,1]/3.25,0.,1.)
            dy=(.30-.46*top)*bell(x-3.,8.)
        relief=strength*.18*protect*bell(y-lower+3.6,2.)*bell(x-2.,8.)
        apply(q,ids,(0.*x,strength*w*dy,relief))
        follow_lashes(q,before,local,side,extra[:1872])
        out+=(q-before)*axis
        diagnostics[str(side)]=dict(before=profile(before,side),after=profile(q,side),coupling=float(strength))
    require(not out[eye].any(),'Moved cornea')
    return out,diagnostics


def bake(blob,k,config=None):
    cfg=config_for(k,'geometry',config)
    doc,buf=parse(blob)
    pr=doc['meshes'][0]['primitives'][0]
    attrs=pr['attributes']
    def read(idx):
        return channel(doc,buf,idx)
    p,m,f,_=readback(blob,k,names=TARGETS)
    uv=read(attrs['TEXCOORD_0'])
    skin,unique,weld=surface_component(p,f,520)
    eye,detail=masks(uv)
    dental,parts=dental_parts(p,f,uv)
    lower=np.concatenate(parts[6:])
    shift,widths=teeth(p,parts,cfg)
    shift+=labial_shape(p,skin,cfg)
    require(not shift[eye|detail].any(),'Moved neutral eye')
    pos=read(attrs['POSITION'])
    rest=(pos.astype(float)+shift*.001).astype('<f4')
    actual=(rest.astype(float)-pos)*1000.
    report={}
    def shade(q,offset,normal,name):
        moving=(offset!=0.).any(1)
        tris=f[moving[f].any(1)]
        if not len(tris):
            return normal.copy()
        aa,bb=[area_vector(x,tris) for x in (q,q+offset)]
        ratio=np.linalg.norm(bb,axis=1)/np.linalg.norm(aa,axis=1)
        entry=dict(flips=int(((aa*bb).sum(1)<=0.).sum()),lo=float(ratio.min()),hi=float(ratio.max()))
        require(entry['flips']==0 and entry['lo']>.35 and entry['hi']<2.1,'Bad '+name+' '+str(entry))
        report[name]=entry
        old,new=[geometric(x,f,weld,unique) for x in (q,q+offset)]
        active=(dental|skin|detail)&(np.linalg.norm(new-old,axis=1)>1.e-7)
        result=normal.copy()
        result[active]=rotate(old[active],new[active],normalize(normal[active]))
        return result
    original=read(attrs['NORMAL']).astype(float)
    normales=shade(p,actual,original,'rest').astype('<f4')
    patch={attrs['POSITION']:rest,attrs['NORMAL']:normales}
    lids={}
    for i,(tag,target) in enumerate(zip(TARGETS,pr['targets'])):
        ip,inorm=target['POSITION'],target['NORMAL']
        dp=read(ip)
        dn=read(inorm)
        motion=np.zeros_like(p)
        if i in (0,1):
            motion+=labial_motion(p,m,skin,cfg,i)
        if i==0:
            motion[lower,1]+=cfg['opening']*1.18
        if i in (0,1,9,10):
            add,lids[tag]=lid_fields(p,m[i]+motion,skin,uv,cfg,i)
            motion+=add
        delta=(dp.astype(float)+motion*.001).astype('<f4')
        change=actual+(delta.astype(float)-dp)*1000.
        endpoint=shade(p+m[i],change,original+dn,tag)
        result=(endpoint-normales).astype('<f4')
        keep=((actual==0.).all(1)&(motion==0.).all(1)&(endpoint==(original+dn)).all(1)
              &(normales==original).all(1))
        result[keep]=dn[keep]
        result[(dp==0.).all(1)&(dn==0.).all(1)&(motion==0.).all(1)&
               (np.abs(result).max(1)<1.e-6)]=0.
        require(np.array_equal(result[eye],dn[eye]) and np.array_equal(delta[eye],dp[eye]),'Eye drift')
        patch[ip],patch[inorm]=delta,result
    require(all(np.isfinite(x).all() for x in patch.values()),'Nonfinite outputs')
    doc['asset']['copyright']+=' AGE V15.8 oral and palpebral response.'
    return repack(doc,buf,patch),dict(controls=cfg,incisor_widths_mm=widths,eyes=lids,areas=report,
                max_mm=float(np.linalg.norm(actual,axis=1).max()),vertices=int((actual!=0.).any(1).sum()))


def tint(blob,k,config=None):
    cfg=config_for(k,'color',config)
    doc,buf=parse(blob)
    pr=doc['meshes'][0]['primitives'][0]
    attr=pr['attributes']
    uv=channel(doc,buf,attr['TEXCOORD_0'])
    p,m,f,_=readback(blob,k,names=TARGETS)
    skin,_,_=surface_component(p,f,520)
    _,parts=dental_parts(p,f,uv)
    idx=attr['COLOR_0']
    old=channel(doc,buf,idx)
    color=old.astype(float)
    for i,ids in enumerate(parts):
        x,y,z=p[ids].T
        a=abs(x)
        u=(a-a.min())/np.ptp(a)
        h=(y-y.min())/np.ptp(y)
        edge=1.-h if i<6 else h
        wall=smooth(.26,.46,abs(u-.5))
        enamel=smooth(.092,.165,color[ids,1])
        mottling=cfg['variation']*(.021*np.cos(1.62*x+.29*y)+.014*np.sin(4.23*x-.19*z))
        roll=1.-.13*wall-.12*smooth(4.,19.,a)-.17*bell(edge-.43,.22)
        edge_accent=smooth(.76,1.,edge)
        gain=(roll+mottling+.07*edge_accent)*(1.28 if i<6 else 1.02)
        tint=np.column_stack([gain*(1.-.05*edge_accent),gain,gain*(1.03+.09*edge_accent)])
        color[ids]*=1.+(cfg['enamel']*enamel)[:,None]*(tint-1.)
    x,a,u,w=lip_frame(p,skin)
    hue=1.-color[:,1]/np.maximum(.01,color[:,0])
    pigment=w*smooth(.53,.67,hue)*cfg['lip']
    lower=1.-smooth(-3.,1.,u)
    roll=.22*bell(a-14.,6.)*bell(u+1.,4.)
    fine=(.014*np.sin(2.9*x+.26*u)+.015*np.sin(1.4*x-.1*u))*cfg['variation']
    red=.90+.05*lower-roll+fine
    green=1.08+.17*lower-roll+fine
    blue=1.04+.15*lower-roll+fine
    live=pigment>0.
    color[live]*=1.+pigment[live,None]*(np.column_stack([red,green,blue])[live]-1.)
    out=np.clip(color,0.,1.).astype('<f4')
    changed=(out!=old).any(1)
    require(not changed[~(live|np.isin(np.arange(len(p)),np.concatenate(parts)))].any(),'Tint leak')
    return repack(doc,buf,{idx:out}),dict(controls=cfg,vertices=int(changed.sum()))

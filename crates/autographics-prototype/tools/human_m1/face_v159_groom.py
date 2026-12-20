"""V15.9 local vascular and fibre response. Camera-independent AGE material controls."""
from pathlib import Path

import numpy as np
from scipy.ndimage import gaussian_filter as blur

from face_v6_model import surface_component
from face_v11_skin import X0,Y0,W,H,noise,read_texture,texture,local_chart
from face_v12_projection import mesh,ROWS
from face_v153 import validate_prefix
from face_v158_hair import Scalp,unit,chart,TILE,SPEC as GROOM,bake as style
from mv_measure import read_json
from nose_v5_mesh import parse,channel,repack
from nose_views import CENTRES
from surface import smooth
from verify import require

SPEC=Path(__file__).with_suffix('.at')
LIMITS={
    'hair':dict(lift=(.15,.75),root=(.35,1.),falloff=(2.,9.),tint=(.32,1.65),ripple=(0.,1.),sheen=(0.,1.),shadow=(0.,.8)),
    'skin':dict(seed=(0,2**32-1),detail=(0.,1.),mottle=(0.,1.),warm=(0.,1.),bounce=(-.05,.1),oil=(0.,1.),beard=(0.,1.))
}


def settings(k,kind,config):
    require(k in ('f1','m1') and kind in LIMITS,'Unknown portrait')
    cfg=read_json(SPEC)[k][kind] if config is None else config
    require(isinstance(cfg,dict) and set(cfg)==set(LIMITS[kind]),'Missing '+kind+' controls')
    for n,(lo,hi) in LIMITS[kind].items():
        require(type(cfg[n]) in ((int,) if n=='seed' else (float,int)) and lo<=cfg[n]<=hi,
                'Invalid '+kind+' control '+n)
    return cfg


def coverage(xyz,ey,mouth):
    x,y,z=xyz.transpose(2,0,1)
    a=abs(x)
    w=smooth(67.,49.,a)*smooth(-58.,-36.,z)*smooth(-72.,-48.,y)*smooth(98.,73.,y)
    w*=1.-smooth(35.,26.,a)*smooth(17.,10.,abs(y-mouth))
    w*=1.-smooth(22.,14.,abs(a-31.))*smooth(12.,6.,abs(y-ey))
    w*=1.-smooth(22.,14.,a)*smooth(3.,-6.,y)
    cheek=np.exp(-((a-37.)/21.)**2-((y-ey+28.)/18.)**2)
    return w,cheek


def dermis(chart,ey,mouth,cfg):
    xyz,valid=chart
    x,y,z=xyz.transpose(2,0,1)
    w,cheek=coverage(xyz,ey,mouth)
    a=abs(x)
    rng=np.random.default_rng(cfg['seed'])
    def spot(mid,cy,width,height):
        return np.exp(-((a-mid)/width)**2-((y-cy)/height)**2)
    # Layer vascular modulation and a second, directionally elongated
    # pore bed. Roughness follows those same pores independent of camera.
    cap=noise(rng,a.shape,(3.7,5.8))
    pores=noise(rng,a.shape,(.92,.64))
    hills=noise(rng,a.shape,(1.8,2.7))
    follicle=blur((rng.random(a.shape)<.085)*rng.uniform(.2,1.,a.shape),(.72,.41))
    pits=follicle-blur(follicle,1.6)
    hair=smooth(mouth+9.,mouth-27.,y-.21*a)
    nose=spot(7.,ey-17.,12.,23.)
    temple=spot(31.,ey-10.,18.,5.5)
    forehead=spot(15.,ey+31.,32.,20.)
    stain=(.28+.83*cheek+.37*forehead)*cfg['mottle']*(3.1*cap+1.8*hills)
    speckle=cfg['detail']*(.36+.85*cheek+.48*nose+.19*forehead)*(4.4*pores-41.*pits+2.*hills)
    flush=cfg['warm']*(cheek+.52*nose+.88*temple)
    beard=cfg['beard']*hair*(6.+78.*follicle)
    dye=stain[...,None]*[.45,.97,1.07]+flush[...,None]*[2.,-5.,-6.]
    dye+=speckle[...,None]*[.98,1.,1.05]-beard[...,None]*[1.15,.96,.79]
    # Break up the continuous oily stripe across the forehead and nose.
    rough=cfg['oil']*(7.+23.*nose+9.*forehead+9.*cheek*cap+18.*pores+80.*pits)
    return valid*w,dye,rough


def skin(blob,k,config=None):
    cfg=settings(k,'skin',config)
    doc,data=parse(blob)
    require(doc['materials'][0]['extras']['age_dermis_v1'],'Unknown skin')
    attr=doc['meshes'][0]['primitives'][0]['attributes']
    p,f=mesh(blob,k)
    ids=surface_component(p,f,520)[0]
    uv=channel(doc,data,attr['TEXCOORD_0']).astype(float)
    ey,mouth=p[ROWS['outer_r'],1],p[ROWS['seam'],1]
    w,dye,rough=dermis(local_chart(p,ids,uv),ey,mouth,cfg)
    alb,orm=[read_texture(doc,data,i) for i in (2,0)]
    slot=orm[Y0//2:(Y0+H)//2,X0//2:(X0+W)//2]
    yy,xx=np.indices(slot.shape[:2])
    protect=((xx+X0//2>=913)&(xx+X0//2<=953)&(yy+Y0//2>=493)&(yy+Y0//2<=565))|(slot[...,3]==0)
    w*=np.repeat(np.repeat(~protect,2,0),2,1)
    old=slot.copy()
    delta=(w*rough).reshape(H//2,2,W//2,2).mean((1,3))
    use=(abs(delta)>.01)&(~protect)
    slot[...,1][use]=np.rint(old[...,1][use]+delta[use]).clip(94,241)
    require(np.array_equal(old[protect],slot[protect]) and
            np.array_equal(slot[...,[0,2,3]],old[...,[0,2,3]]),'Contact optics changed')
    layer=alb[Y0:Y0+H,X0:X0+W,:3]
    prior=layer.copy()
    layer[:]=np.rint(prior+w[...,None]*dye).clip(0,255)
    color=channel(doc,data,attr['COLOR_0']).copy()
    area,cheek=coverage(p[ids,None],ey,mouth)
    factor=1.+cfg['bounce']*area*cheek
    color[ids]=np.minimum(1.,color[ids]*factor)
    result=repack(doc,texture(doc,texture(doc,data,2,alb),0,orm),{attr['COLOR_0']:color})
    return result,dict(controls=cfg,albedo=int(np.any(layer!=prior,2).sum()),film=int(np.any(old!=slot,2).sum()))


def hair(blob,k,config=None):
    cfg=settings(k,'hair',config)
    old,info=style(blob,k)
    doc,data=parse(old)
    attr=doc['meshes'][0]['primitives'][0]['attributes']
    n=doc['accessors'][attr['POSITION']]['count']-info['vertices']
    p=(channel(doc,data,attr['POSITION']).astype(float)-CENTRES[k])*1000.
    uv=channel(doc,data,attr['TEXCOORD_0']).copy()
    dye=channel(doc,data,attr['COLOR_0']).copy()
    scalp=Scalp(p[:n],k,read_json(GROOM)[k])
    points=p[n:]-scalp.center
    d=unit(points)
    theta=np.arctan2(d[:,0],d[:,2])
    lift=np.linalg.norm(points,axis=1)-scalp.radius(d)
    m=scalp.margin(d)
    bins=np.linspace(-1.24,1.24,91)
    profile=np.array([np.percentile(m[(abs(theta-c)<.024)&(lift>.08)],2.2) for c in bins])
    margin=m-np.interp(theta,bins,blur(profile,.92))
    # Estimate the actual exposed fringe rather than the nominal cap.
    w=smooth(1.20,.90,abs(theta))*smooth(cfg['falloff']+1.4,2.5,margin)
    base=smooth(5.,.68,lift)
    root=cfg['lift']*smooth(cfg['falloff'],-2.4,margin)*(.37+.63*base)
    root*=.86+.14*np.cos(93.*theta+margin*.57)
    warm=np.array([.69,.38,.27]) if scalp.female else np.array([.56,.29,.18])
    local=root[:,None]*warm+(1.-root[:,None])*scalp.c['tint']
    # Two correlated wavelengths follow the sweep across the part. Avoid
    # random per-vertex noise that swims when the edge moves across a pixel.
    x,y,z=points.T
    vein=.35*np.sin(.24*y+.23*z+.8*np.cos(.13*x))+.22*np.cos(.56*y+.42*z+.17*x)
    crown=smooth(.35,.77,d[:,1])*(1.-w)
    gain=1.+crown*(cfg['tint']*(1.+cfg['ripple']*vein)-1.)
    weight=(w*cfg['root'])[:,None]
    dye[n:]=np.clip(dye[n:]*gain[:,None]*(1.-weight)+weight*local,0.,1.)
    uv[n:][w>.28]=chart(.077,.027)
    # Roll normals about a continuous crest field. Preserve root normals,
    # cap the tilt to keep every strand in the same shading hemisphere.
    ns=channel(doc,data,attr['NORMAL']).copy()
    wave=np.sin(.52*y+.61*z+.17*x+1.3*np.cos(.27*x-.08*z))
    scallop=.32*wave+.17*np.sin(.87*y+.63*z+.31*x-.5)
    spin=np.column_stack([.34*np.sin(.15*y+.17*z),d[:,2],-d[:,1]])
    tilt=(cfg['ripple']*crown*scallop)[:,None]*spin
    ns[n:]=unit(ns[n:].astype(float)+tilt)
    alb=read_texture(doc,data,2)
    orm=read_texture(doc,data,0)
    x,y,r,b=TILE
    layer=alb[y:b,x:r,:3]
    slot=orm[y//2:b//2,x//2:r//2]
    # Keep the non-anisotropic constant UV square isolated from the ribbons.
    strip=layer.astype(float)
    high=strip-blur(strip,(6.2,1.5,0))
    v=np.rint(strip+cfg['ripple']*.74*high).clip(8,183)
    v[:30,:26]=strip[:30,:26]
    layer[:]=v
    slot[...,0][slot[...,2]>230]=np.rint((1.-cfg['shadow'])*slot[...,0][slot[...,2]>230]).clip(10,210)
    strand=slot[...,2]>230
    # Roughness variation follows each fibre and breaks up the flat shine.
    absorb=1.-smooth(24.,128.,layer[::2,::2,0].astype(float))
    target=251.-cfg['sheen']*(16.+49.*absorb)
    slot[...,1][strand]=np.rint(target[strand]).clip(148,255)
    result=repack(doc,texture(doc,texture(doc,data,2,alb),0,orm),
                  {attr['COLOR_0']:dye,attr['TEXCOORD_0']:uv,attr['NORMAL']:ns})
    validate_prefix(blob,result)
    return result,dict(controls=cfg,roots=int((w>.28).sum()),vertices=info['vertices'],
                       triangles=info['triangles'],groups=info['groups'])

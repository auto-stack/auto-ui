"""Retain V11 pigment detail, vary skin gloss, absorption and relief in face space."""
from pathlib import Path

import numpy as np
from scipy.ndimage import gaussian_filter

from face_v6_model import surface_component
from face_v11_skin import local_chart,read_texture,texture,X0,Y0,H,W
from mv_measure import read_json
from nose_v5_mesh import parse,channel,repack
from nose_views import CENTRES
from surface import smooth
from verify import require

SPEC=Path(__file__).with_suffix('.at')


def check(c):
    require(set(c)=={'scale','oil','flush','scatter','smooth'} and
            len(c['scale'])==3 and all(type(x) in (float,int) and .83<=x<=1.24 for x in c['scale']),
            'Unexpected skin controls')
    require(all(type(c[k]) in (float,int) and 0.<=c[k]<=1. for k in ('flush','oil','scatter','smooth')),
            'Invalid oil, flush, scattering or smoothing control')


def fields(p,seam):
    """Continuous weights in millimetres. Preserve the moving lid margin and oral seam."""
    x,y,z=np.moveaxis(p,-1,0)
    a=abs(x)
    def zone(cx,cy,sx,sy):
        return np.exp(-((a-cx)/sx)**2-((y-cy)/sy)**2)
    support=smooth(-72.,-31.,z)*smooth(-93.,-55.,y)*smooth(132.,100.,y)*smooth(72.,60.,a)
    support*=1.-smooth(29.,21.,a)*smooth(18.,10.,abs(y-seam))
    support*=1.-smooth(22.,14.,abs(a-31.))*smooth(11.,5.,abs(y-36.))
    nose=zone(0.,4.,13.,26.)
    tip=zone(5.,-11.,12.,10.)
    cheek=zone(39.,8.,19.,16.)
    brow=zone(0.,61.,31.,18.)
    chin=zone(0.,-61.,17.,12.)
    temple=zone(51.,42.,12.,28.)
    orbit=zone(30.,24.,12.,6.)
    return support,cheek,tip,np.maximum(nose,.63*brow)+.32*chin,temple,orbit


def optics(p,mask,seam,c,albedo,orm):
    weight,cheek,tip,oil,temple,orbit=fields(p,seam)
    weight*=mask
    # Keep the occlusion/contact patch authored for the seam intact.
    yy,xx=np.indices((H,W))
    preserve=(xx//2+X0//2>=913)&(xx//2+X0//2<=953)&(yy//2+Y0//2>=493)&(yy//2+Y0//2<=565)
    weight[preserve]=0.
    region=albedo[Y0:Y0+H,X0:X0+W,:3]
    base=region.astype(float)
    # Dampen the low-mid-frequency pigment mottling but retain follicle detail.
    mottling=gaussian_filter(base,(1.8,1.8,0))-gaussian_filter(base,(7.,7.,0))
    delta=-mottling*np.clip(c['smooth']*(.8+.21*cheek),0.,1.)[...,None]
    region[:]=np.rint(np.clip(base+weight[...,None]*delta,0.,255.)).astype('u1')
    slot=orm[Y0//2:(Y0+H)//2,X0//2:(X0+W)//2]
    def area(q):
        return q.reshape(H//2,2,W//2,2).mean((1,3))
    w=area(weight)
    old=slot.copy()
    rough=.709-.181*c['oil']*oil-.074*tip-.052*cheek+.041*temple+.036*orbit
    thickness=.18+.21*cheek+.31*tip+.09*temple
    diffusion=c['scatter']+.11*cheek-.17*oil-.091*orbit
    for j,target in [(1,rough),(2,thickness),(3,diffusion)]:
        v=.71*w
        slot[...,j]=np.clip(np.rint(slot[...,j]*(1.-v)+255.*area(target)*v),0.,255.)
    require(np.array_equal(slot[area(preserve)>0],old[area(preserve)>0]),'Oral contact map changed')
    return dict(changed_orm=int((old!=slot).any(2).sum()),
                changed_albedo=int((base!=region).any(2).sum()),
                t_roughness=[float(q[:,:,1][(w>.45)&(area(oil)>.6)].mean()/255.) for q in (old,slot)])


def bake(blob,k,*,config=None):
    c=config if config is not None else read_json(SPEC)[k]
    check(c)
    doc,buf=parse(blob)
    require(doc['nodes'][0]['name']==k and k in ('f1','m1'),'Unregistered V12 actor')
    mat=doc['materials'][0]
    require(mat['extras'].get('age_dermis_v1') and mat['name']=='AGE_V11_dermis',
            'Expected registered bare V12 skin')
    prim=doc['meshes'][0]['primitives'][0]
    a=prim['attributes']
    read=lambda i:channel(doc,buf,i)
    p=read(a['POSITION']).astype(float)*1000.-np.array(CENTRES[k])*1000.
    skin,_,_=surface_component(p,read(prim['indices']).reshape(-1,3),520)
    uv=read(a['TEXCOORD_0']).astype(float)
    rgb=read(a['COLOR_0']).copy()
    seam=p[520,1]
    weight,cheek,tip,oil,temple,orbit=fields(p,seam)
    x,y,z=p.T
    regional=(.65*cheek+.55*tip)[:,None]*c['flush']*[.109,-.041,-.036]
    regional+=orbit[:,None]*[.012,-.045,-.006]+temple[:,None]*[-.035,-.04,-.042]
    ear=smooth(61.,72.,abs(x))*smooth(-42.,-69.,z)*np.exp(-((y-14.)/28.)**2)
    gains=1.+smooth(-154.,-87.,y)[:,None]*(np.array(c['scale'])-1.)
    gains+=weight[:,None]*regional+ear[:,None]*[.095,-.066,-.025]
    rgb[skin]=np.clip(rgb[skin]*gains[skin],.001,1.)
    alb=read_texture(doc,buf,2)
    orm=read_texture(doc,buf,0)
    require(orm.shape==(1024,1024,4) and alb.shape==(2048,2048,4),'Unsupported texture size')
    stats=optics(*local_chart(p,skin,uv),seam,c,alb,orm)
    stats.update(config=c,version=13)
    for i,pixels in ((0,orm),(2,alb)):
        buf=texture(doc,buf,i,pixels)
    mat['name']='AGE_V13_dermis'
    doc['asset']['copyright']+=' AGE V13 regional dermis.'
    return repack(doc,buf,{a['COLOR_0']:rgb}),stats

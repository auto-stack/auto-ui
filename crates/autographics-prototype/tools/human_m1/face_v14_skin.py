"""V14 facial pigment and spatially filtered film roughness. Preserve seam occlusion."""
from pathlib import Path

import numpy as np
from scipy.ndimage import gaussian_filter

from face_v6_model import surface_component
from face_v11_skin import local_chart,read_texture,texture,X0,Y0,H,W
from face_v13_skin import fields,check
from mv_measure import read_json
from nose_v5_mesh import parse,channel,repack
from nose_views import CENTRES
from surface import smooth
from verify import require

SPEC=Path(__file__).with_suffix('.at')


def accents(p,seam):
    x,y,z=np.moveaxis(p,-1,0)
    a=abs(x)
    front=smooth(-36.,-8.,z)
    lips=smooth(25.,15.,a)*smooth(11.,5.,abs(y-seam))*front
    rim=smooth(36.,25.,a)*smooth(23.,13.,abs(y-seam))*front*(1.-lips)
    cheek=np.exp(-((a-39.)/18.)**2-((y-4.)/16.)**2)
    return lips,rim,cheek


def optics(p,mask,seam,c,albedo,orm):
    weight,cheek,tip,oil,temple,orbit=fields(p,seam)
    lips,rim,_=accents(p,seam)
    weight=np.maximum(weight,.65*rim)*mask
    yy,xx=np.indices((H,W))
    preserve=(xx//2+X0//2>=913)&(xx//2+X0//2<=953)&(yy//2+Y0//2>=493)&(yy//2+Y0//2<=565)
    weight[preserve]=0.
    region=albedo[Y0:Y0+H,X0:X0+W,:3]
    base=region.astype(float)
    # Dampen blotchy low-frequency pigment without blurring high frequencies.
    mid=gaussian_filter(base,(2.,2.,0))-gaussian_filter(base,(11.,11.,0))
    tint=base*(rim[:,:,None]*[.013,.004,-.004]+orbit[:,:,None]*[.026,.018,.015])
    region[:]=np.rint(np.clip(base+weight[...,None]*(tint-c['smooth']*mid),0.,255.)).astype('u1')
    slot=orm[Y0//2:(Y0+H)//2,X0//2:(X0+W)//2]
    def area(q):
        return q.reshape(H//2,2,W//2,2).mean((1,3))
    w=area(weight)
    old=slot.copy()
    # Narrower oily lobe along bridge. A correlated component follows the
    # underlying pigment at pore scale, with roughness bounded to avoid sparkle.
    texture_detail=base[:,:,1]-gaussian_filter(base[:,:,1],1.6)
    micro=.026*np.tanh(texture_detail/3.)
    rough=.638-.21*c['oil']*oil-.085*tip-.066*cheek+.035*temple+.04*orbit+.045*rim+micro
    thickness=.235+.18*cheek+.34*tip+.082*temple+.08*rim
    diffusion=c['scatter']+.13*cheek-.13*oil-.06*orbit+.09*rim
    for j,target in [(1,rough.clip(.39,.85)),(2,thickness),(3,diffusion)]:
        v=.87*w
        slot[:,:,j]=np.clip(np.rint(slot[:,:,j]*(1.-v)+255.*area(target)*v),0,255).astype('u1')
    require(np.array_equal(slot[area(preserve)>0],old[area(preserve)>0]),'Contact patch changed')
    return dict(changed_orm=int((old!=slot).any(2).sum()),
                changed_albedo=int((base!=region).any(2).sum()),
                t_roughness=[float(q[:,:,1][(w>.45)&(area(oil)>.6)].mean()/255.) for q in (old,slot)])


def bake(blob,k,*,config=None):
    c=config if config is not None else read_json(SPEC)[k]
    check(c)
    doc,buf=parse(blob)
    require(doc['nodes'][0]['name']==k and k in ('f1','m1'),'Unregistered V13 actor')
    mat=doc['materials'][0]
    require(mat['extras'].get('age_dermis_v1') and mat['name']=='AGE_V13_dermis',
            'Expected registered bare V13 skin')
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
    lips,rim,_=accents(p,seam)
    regional=(.64*cheek+.42*tip)[:,None]*c['flush']*[.092,-.041,-.026]
    regional+=orbit[:,None]*[.12,.085,.053]+temple[:,None]*[.027,.012,.008]
    ear=smooth(61.,72.,abs(x))*smooth(-42.,-69.,z)*np.exp(-((y-14.)/28.)**2)
    gains=1.+smooth(-154.,-87.,y)[:,None]*(np.array(c['scale'])-1.)
    gains+=weight[:,None]*regional+ear[:,None]*[.076,-.022,-.012]
    gains+=rim[:,None]*[.047,.022,.015]+lips[:,None]*([.042,.093,.09] if k=='f1' else [.095,.029,.021])
    rgb[skin]=np.clip(rgb[skin]*gains[skin],.001,1.)
    alb=read_texture(doc,buf,2)
    orm=read_texture(doc,buf,0)
    require(orm.shape==(1024,1024,4) and alb.shape==(2048,2048,4),'Unsupported texture size')
    stats=optics(*local_chart(p,skin,uv),seam,c,alb,orm)
    stats.update(config=c,version=14)
    for i,pixels in ((0,orm),(2,alb)):
        buf=texture(doc,buf,i,pixels)
    mat['name']='AGE_V14_dermis'
    doc['asset']['copyright']+=' AGE V14 regional film.'
    return repack(doc,buf,{a['COLOR_0']:rgb}),stats

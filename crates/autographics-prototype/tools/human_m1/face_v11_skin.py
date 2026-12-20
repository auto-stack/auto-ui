"""Skin pigment, local optical thickness and correlated microrelief for AGE adults."""
from io import BytesIO
from pathlib import Path

import numpy as np
from PIL import Image
from scipy.ndimage import gaussian_filter as blur
from scipy.spatial import cKDTree

from face_v6_model import surface_component
from face_v11_spectra import palette
from mv_measure import read_json
from nose_portrait import png
from nose_v5_mesh import parse,channel,repack
from nose_views import CENTRES
from surface import smooth
from verify import require

SPEC=Path(__file__).with_suffix('.at')
BOUNDS={'reflectance_y':(.15,.48),'flush':(0.,1.),'stubble':(0.,1.),
        'freckles':(0.,1.),'relief':(.12,.74)}
# Face and ears only. Groom, enamel, hair, tongue and cornea have separate UVs.
X0,Y0=1504,640
W,H=514,830


def check(cfg):
    require(set(cfg)=={'seed',*BOUNDS} and type(cfg['seed']) is int and 0<=cfg['seed']<2**32,
            'Invalid skin configuration')
    for k,(lo,hi) in BOUNDS.items():
        require(type(cfg[k]) in (int,float) and lo<=cfg[k]<=hi,'Skin control out of range '+k)


def read_texture(doc,buf,i):
    block=doc['bufferViews'][doc['images'][i]['bufferView']]
    j=block['byteOffset']
    with Image.open(BytesIO(buf[j:j+block['byteLength']])) as im:
        return np.array(im)


def texture(doc,buf,i,values):
    index=doc['images'][i]['bufferView']
    data=png(values)
    doc['bufferViews'][index].update(byteOffset=len(buf),byteLength=len(data))
    return buf+data


def noise(rng,shape,sigma):
    a=blur(rng.standard_normal(shape),sigma,mode='wrap')
    return (a-a.mean())/max(a.std(),.00001)


def relief(rng):
    """Generate a tileable tangent map from an anisotropic pore height field."""
    shape=(256,256)
    pits=blur((rng.random(shape)<.047)*rng.uniform(.45,1.,shape),(.68,.56),mode='wrap')
    height=-pits*3.8+noise(rng,shape,(2.1,.94))*.053+noise(rng,shape,(.52,.48))*.035
    def slope(i):
        return .5*(np.roll(height,1,i)-np.roll(height,-1,i))
    n=np.stack([slope(1),slope(0),np.ones(shape)],axis=2)
    n/=np.linalg.norm(n,axis=2,keepdims=True)
    return np.dstack([np.rint(127.5+127.5*n),np.full(shape,255)]).astype('u1')


def local_chart(p,skin,uv):
    chosen=skin&(uv[:,0]>.72)&(uv[:,0]<.998)&(uv[:,1]>.30)&(uv[:,1]<.74)
    yy,xx=np.indices((H,W))
    pixels=np.stack([xx+X0+.5,yy+Y0+.5],axis=2)
    dist,ids=cKDTree(uv[chosen]*2048.).query(pixels,k=4)
    w=1./(.04+dist**2)
    w/=w.sum(2,keepdims=True)
    xyz=np.einsum('ijk,ijkl->ijl',w,p[chosen][ids])
    return xyz,smooth(8.,2.,dist[:,:,0])


def pigments(rng,p,mask,alb,orm,cfg,seam):
    x,y,z=p.transpose(2,0,1)
    a=abs(x)
    sq=lambda x:np.exp(-x*x)
    # Blend in physical coordinates to keep adjacent UV islands consistent.
    eyes=sq((a-31.)/16.)*sq((y-35.)/10.)
    cheeks=sq((a-39.)/22.)*sq((y-3.)/19.)
    t_zone=sq(a/17.)*sq((y-10.)/27.)+.72*sq(a/29.)*sq((y-69.)/22.)
    lip=smooth(28.,20.,a)*smooth(16.,9.,abs(y-seam))
    face=mask*smooth(-68.,-27.,z)*smooth(-88.,-62.,y)*smooth(121.,83.,y)*smooth(72.,56.,a)
    face*=1.-lip
    face*=1.-.91*eyes
    jaw=smooth(0.,-42.,y)*smooth(69.,46.,a)
    beard=cfg['stubble']*np.maximum(jaw*smooth(-24.,-58.,y-abs(x)*.12),
              .76*sq((a-11.)/16.)*sq((y-seam-12.)/5.))
    # Regional pigment is distinct from illumination. Pigment, roughness
    # and hair coverage share coordinates and frequency bands.
    shape=x.shape
    coarse=noise(rng,shape,9.6)
    fine=noise(rng,shape,1.65)
    medium=noise(rng,shape,3.8)
    freckle=blur((rng.random(shape)<.003)*rng.random(shape),.76)
    follicle=blur((rng.random(shape)<.20)*rng.random(shape),(.52,.55))
    blood=cfg['flush']*(.49*medium+.34*fine+.55*coarse)
    variation=(blood[:,:,None]*[.012,-.034,-.024]+
               (.018*medium+.013*fine+.013*coarse)[:,:,None])
    marks=cfg['freckles']*(2.45*cheeks+.32)*freckle
    variation-=marks[:,:,None]*[.57,.87,1.]
    variation-=beard[:,:,None]*(.091+.78*follicle[:,:,None])*[1.20,1.,.79]
    region=alb[Y0:Y0+H,X0:X0+W,:3]
    mod=1.+face[:,:,None]*(variation-.044)
    region[:]=np.clip(np.rint(region*mod.clip(.40,1.1)**(1./2.2)),0,255).astype('u1')
    slot=orm[Y0//2:(Y0+H)//2,X0//2:(X0+W)//2]
    yy,xx=np.indices(slot.shape[:2])
    # The inner lip seam owns its occlusion and dry contact mask.
    hold=(xx+X0//2>=913)&(xx+X0//2<=953)&(yy+Y0//2>=493)&(yy+Y0//2<=565)
    def area(a):
        return a.reshape(H//2,2,W//2,2).mean((1,3))
    w=area(face)*(~hold)
    rough=.729-.11*t_zone+.044*cheeks+.05*beard+.022*medium+.027*fine
    thin=.135+.235*cheeks+.13*eyes+.095*t_zone
    scatter=.66+.20*cheeks-.16*beard
    before=slot.copy()
    for i,want in [(1,rough),(2,thin),(3,scatter)]:
        weight=w*(.84 if i==1 else .72)
        slot[:,:,i]=np.clip(np.rint((1.-weight)*slot[:,:,i]+255.*weight*area(want)),0,255)
    require(np.array_equal(slot[hold],before[hold]),'Contact optics changed')
    return dict(orm_texels=int((slot!=before).any(2).sum()),albedo_support=int((face>.4).sum()))


def bake(blob,actor,spectra,config=None):
    cfg=read_json(SPEC)[actor] if config is None else config
    check(cfg)
    prior=palette(spectra,cfg['reflectance_y'])
    doc,buf=parse(blob)
    pr=doc['meshes'][0]['primitives'][0]
    mat=doc['materials'][0]
    require(doc['nodes'][0]['name']==actor and actor in ('f1','m1') and
            mat['extras'].get('age_skin_closeup_v1') and not mat['extras'].get('age_dermis_v1'),
            'Expected a registered V10-derived bare portrait')
    a=pr['attributes']
    read=lambda i:channel(doc,buf,i)
    p=read(a['POSITION']).astype(float)*1000.-np.array(CENTRES[actor])*1000.
    f=read(pr['indices']).reshape(-1,3)
    skin,_,_=surface_component(p,f,520)
    uv=read(a['TEXCOORD_0']).astype(float)
    rgb=read(a['COLOR_0']).astype(float)
    x,y,z=p.T
    seam=p[520,1]
    side=abs(x)
    sq=lambda x:np.exp(-x*x)
    base=np.array([.574,.309,.232] if actor=='f1' else [.528,.265,.18])
    zone=skin*smooth(-160.,-102.,y)
    lips=smooth(29.,20.,side)*smooth(17.,10.,abs(y-seam))*smooth(-26.,-10.,z)
    orbital=sq((side-31.)/17.)*sq((y-36.)/9.)*smooth(-37.,-16.,z)
    zone*=1.-lips
    zone*=1.-.63*orbital
    scale=np.array(prior['linear_rgb'])/base
    rgb*=1.+zone[:,None]*(.65*(scale-1.)+.026)
    # Soft capillary and suborbital tints. No baked highlight or face photograph.
    front=zone*smooth(-56.,-16.,z)
    cheek=sq((side-39.)/19.)*sq((y-4.)/16.)
    nose=sq(side/20.)*sq((y+11.)/11.)
    ear=smooth(58.,72.,side)*sq((y-12.)/30.)*smooth(-44.,-69.,z)
    redness=cfg['flush']*(front*(cheek+.82*nose)+ear*zone)
    rgb*=1.+redness[:,None]*[.049,-.126,-.075]
    shadow=sq((side-30.)/16.)*sq((y-25.)/5.0)*front
    rgb*=1.+shadow[:,None]*[-.062,-.099,-.021]
    orm,alb=read_texture(doc,buf,0),read_texture(doc,buf,2)
    require(orm.shape==(1024,1024,4) and alb.shape==(2048,2048,4),'Unknown atlas format')
    rng=np.random.default_rng(cfg['seed'])
    stats=pigments(rng,*local_chart(p,skin,uv),alb,orm,cfg,seam)
    for i,data in enumerate([orm,relief(rng),alb]):
        buf=texture(doc,buf,i,data)
    mat['extras']['age_dermis_v1']=True
    mat['normalTexture']['scale']=cfg['relief']
    mat['name']='AGE_V11_dermis'
    doc['asset']['copyright']+=' Regional colour prior from NIST M38597 and CIE D65. Procedural AGE V11 appearance.'
    stats.update(prior=prior,config=cfg)
    return repack(doc,buf,{a['COLOR_0']:np.clip(rgb,.001,1.).astype('<f4')}),stats

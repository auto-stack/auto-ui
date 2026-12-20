"""Bake a V10 adult from a registered V9 head. No held-out samples are read."""
from copy import deepcopy
from io import BytesIO
import numpy as np
from PIL import Image
from scipy.ndimage import gaussian_filter
from scipy.spatial import cKDTree

from face_v6_model import surface_component,rotate
from face_v8_topology import geometric
from face_v9_surface_check import identify,load
from face_v10_motion import BEATS,NAMES,aim,look,express,incisors
from nose_portrait import png
from nose_v5_mesh import parse,channel,repack
from nose_views import CENTRES
from surface import normals,normalize,smooth
from verify import require


def optics(doc,buf,skin,uv,p,rgb,actor,gray):
    """Regional oil film, pore variation and chromatic falloff. Preserve all non-skin islands."""
    image=doc['images'][0]
    require(image['name']=='v9_regional_skin_cornea','Expected V9 optics')
    block=doc['bufferViews'][image['bufferView']]
    offset=block['byteOffset']
    orm=np.array(Image.open(BytesIO(buf[offset:offset+block['byteLength']])))
    require(orm.shape==(1024,1024,4),'Missing optical atlas')
    x,y,z=p.T
    a=abs(x)
    active=skin&(uv[:,0]>.74)&(uv[:,0]<.98)&(uv[:,1]>.33)&(uv[:,1]<.68)
    g=lambda u,s:np.exp(-(u/s)**2)
    face=skin*smooth(-74.,-30.,z)*smooth(-84.,-56.,y)*smooth(133.,82.,y)
    cheeks=g(a-39.,24.)*g(y-3.,22.)
    lips=g(a,21.)*g(y-p[520,1],7.)
    orbit=g(a-31.,16.)*g(y-36.,10.)
    oil=g(a,15.)*g(y-14.,29.)+g(a,40.)*g(y-68.,18.)
    if not gray:
        # Authored look, not a recovered absolute reflectance.
        warm=(cheeks+.45*oil+.62*orbit)*face
        rgb*=1.+warm[:,None]*[.081,-.033,-.029]
        rgb*=1.-(.16*orbit*face)[:,None]
        rgb*=1.+(face*g(a,25.)*g(y-p[520,1],10.))[:,None]*[.16,.12,.21]
        if actor=='m1':
            rgb*=1.-(face*g(a,45.)*g(y+56.,19.)*(1.-lips))[:,None]*[.115,.056,.026]
    yy,xx=np.indices((400,256))
    dist,idx=cKDTree(uv[active]*1024.-.5).query(np.stack([xx+768,yy+320],axis=2))
    slot=orm[320:720,768:1024]
    support=smooth(3.8,1.,dist)*(slot[:,:,3]>0)
    def paint(values):
        return gaussian_filter((face*values)[active][idx],1.2)*support
    pore=np.random.default_rng(1010).normal(size=yy.shape)
    r=paint(14.*cheeks+17.*lips-19.*oil-11.*orbit+6.)+paint(1.)*pore*4.5
    for i,delta in [(1,r),(2,paint(17.*cheeks+6.*oil)),(3,paint(-9.*oil+13.*cheeks))]:
        slot[:,:,i]=np.clip(np.rint(slot[:,:,i]+delta),0,255)
    data=png(orm)
    block.update(byteOffset=len(buf),byteLength=len(data))
    image['name']='v10_regional_optics'
    return buf+data,int((support>0).sum())


def animate(doc,buf,streams,tr):
    mesh=doc['meshes'][0]
    prim=mesh['primitives'][0]
    for name in NAMES[4:]:
        target={}
        for key,index in prim['targets'][0].items():
            acc=deepcopy(doc['accessors'][index])
            acc['bufferView']=len(doc['bufferViews'])
            doc['bufferViews'].append(dict(buffer=0,byteOffset=0,byteLength=0))
            target[key]=len(doc['accessors'])
            doc['accessors'].append(acc)
        prim['targets'].append(target)
        mesh['weights'].append(0.)
        mesh['extras']['targetNames'].append(name)
    r,w=doc['animations'][0]['samplers']
    times,values=tr
    require(r['input']==w['input'] and times[-1]<BEATS[0][0],'Unexpected motion track')
    keys=np.zeros((len(times)+len(BEATS),len(NAMES)))
    keys[:len(times),:4]=values
    for j,(_,idx) in enumerate(BEATS,len(times)):
        if idx is not None:
            keys[j,idx]=1.
    streams[r['input']]=np.r_[times,[s for s,_ in BEATS]].astype('<f4')[:,None]
    rot=channel(doc,buf,r['output'])
    streams[r['output']]=np.vstack([rot,np.tile(rot[-1],(len(BEATS),1))])
    streams[w['output']]=keys.astype('<f4').reshape(-1,1)


def complexion(rgb,p,skin,brow,actor):
    """Synthetic characters use authored colours only, including the lip margin."""
    x,y,z=p.T
    a=abs(x)
    u=y-p[520,1]
    female=actor=='f1'
    tint=np.array([1.335,.733,.560] if female else [1.23,.628,.435])
    rgb*=1.+(skin*smooth(-157.,-107.,y))[:,None]*(tint-1.)
    g=lambda t:np.exp(-t*t)
    span=np.sqrt(np.maximum(0.,1.-(a/24.)**2))
    bow=1.4*g((a-5.4)/3.5)-.6*g(a/3.4)
    band=smooth(-1.5,1.1,(7.6+bow)*span-u)*smooth(-1.5,.9,u+8.2*span)
    area=skin*smooth(27.,19.,a)*smooth(-13.,-5.,z+.014*x*x)
    red=np.array([1.32,.53,.69] if female else [1.13,.76,.81])
    rgb*=1.+(area*band)[:,None]*(red-1.)
    rgb*=1.-(.33*area*g(u/.85))[:,None]
    rgb[brow]*=[.68,.48,.40]
    for side in (-1,1):
        ids=np.flatnonzero(brow&(side*x>0))[:630]
        t=np.repeat(np.linspace(0.,1.,90),7)
        edge=np.tile(np.abs(np.linspace(-1.,1.,7)),90)
        blend=1.-smooth(0.,.2,t)*smooth(1.,.79,t)*(1.-.82*edge**2)
        rgb[ids]+=blend[:,None]*(.35*tint-rgb[ids])


def bake(blob,actor,template,train,*,planar=False,gray=False):
    p,m,f,tr=load(blob,actor)
    raw,actions,ref,_=load(template,actor)
    require(len(p)==len(raw) and np.array_equal(f,ref),'Changed V9 topology')
    tags=dict(identify(raw,actions,ref))
    skin,unique,weld=surface_component(p,f,520)
    ball=tags['orbital']==1
    teeth=tags['oral']==1
    tongue=tags['oral']==2
    doc,buf=parse(blob)
    doc['materials'][0]['extras']['age_eye_optics_v1']=True
    pr=doc['meshes'][0]['primitives'][0]
    a=pr['attributes']
    read=lambda key:channel(doc,buf,key)
    rgb=read(a['COLOR_0']).astype(float)
    uv=read(a['TEXCOORD_0']).astype(float)
    require(not (((abs(uv[:,0]-.65)<.082)&(abs(uv[:,1]-.045)<.032))&~ball).any(),'Reserved optical tile')
    sockets=aim(p,ball,uv,rgb,planar)
    if not gray and doc['materials'][0]['name']=='clay':
        complexion(rgb,p,skin,tags['orbital']==2,actor)
        doc['materials'][0]['name']='AGE_V10_studio'
    buf,painted=optics(doc,buf,skin,uv,p,rgb,actor,gray)
    # Correct mandible and mouth-corner motion first. Every following viseme
    # inherits the same maxillary clearance and independently keyed tongue.
    visemes=list(express(p,m,skin,train))
    down=look(p,ball,m[3],sockets,11.,-10.)
    up=look(p,ball,m[3],sockets,-8.,6.)
    moves=np.array([*m,down,up,*visemes])
    crown,tri,color=incisors(p,teeth,tongue,actor)
    # V9 fitted jaws have a deeper inner vestibule than the studio template.
    # Use a compact arch on this rig and retract its tongue by the same amount.
    if not np.array_equal(p[teeth],raw[teeth]):
        crown[:,0]=p[520,0]+(crown[:,0]-p[520,0])*.83
        high=crown[:,1].max()
        crown[:,2]+=-1.7+.004*(crown[:,0]-p[520,0])**2
        crown[:,1]=high+.73*(crown[:,1]-high)
        p[tongue,2]-=1.8
    p[tongue,2]-=2.65
    moves[6,tongue]+=[0.,-.85,-1.55]
    moves[7,tongue]+=[0.,1.6,-.30]
    moves[8,tongue]+=[0.,.5,-1.15]
    rgb[tongue]=[.19,.048,.052]
    root=smooth(6.,9.,p[teeth,1]-p[teeth,1].min())[:,None]
    rgb[teeth]=rgb[teeth]*[1.94,1.83,1.63]*(1.-root)+[.24,.061,.053]*root
    # All mandibular crowns share one rigid transform at each key.
    low=np.zeros((len(moves),3))
    low[0]=[0.,-11.,-2.1]
    low[6]=.53*low[0]
    low[7]=.17*low[0]
    low[8]=[0.,-.25,-.06]
    origin=np.array(CENTRES[actor])*1000.
    out={}
    def put(key,old,new):
        out[a[key]]=np.vstack([old,new]).astype(read(a[key]).dtype)
    n=read(a['NORMAL']).astype(float)
    put('POSITION',(p+origin)*.001,(crown+origin)*.001)
    put('NORMAL',n,normals(crown,tri))
    put('COLOR_0',np.clip(rgb,.001,1.),color)
    put('TEXCOORD_0',uv,np.tile([.895,.045],(len(crown),1)))
    for key,value in [('JOINTS_0',[0,1,0,0]),('WEIGHTS_0',[0.,1.,0.,0.])]:
        put(key,read(a[key]),np.tile(value,(len(crown),1)))
    out[pr['indices']]=np.vstack([f,tri+len(p)]).astype('<u4').reshape(-1,1)
    animate(doc,buf,out,tr)
    neutral=geometric(p,f,weld,unique)
    for i,target in enumerate(pr['targets']):
        d=moves[i]
        if i<4:
            old=read(target['POSITION']).astype(float)*1000.
            src=normalize(n+read(target['NORMAL']))
            before=geometric(p+old,f,weld,unique)
        else:
            src,before=n,neutral
        new=rotate(before,geometric(p+d,f,weld,unique),src)
        if i in (4,5):
            for side,(c,_) in sockets.items():
                take=ball&(side*p[:,0]>0)
                rotation=np.linalg.lstsq(p[take]-c,(p+d)[take]-c,rcond=None)[0]
                new[take]=n[take]@rotation
        out[target['POSITION']]=(np.vstack([d,np.tile(low[i],(len(crown),1))])*.001).astype('<f4')
        out[target['NORMAL']]=np.vstack([new-n,np.zeros_like(crown)]).astype('<f4')
    require(all(np.isfinite(v).all() for v in out.values()),'Non-finite stream')
    doc['asset']['copyright']+=' AGE V10 ocular optics, train-median soft tissue response and speech controls.'
    return repack(doc,buf,out),dict(names=list(NAMES),mandibular_rows=len(crown),base_rows=len(p),
        optical_texels=painted,eye_radii_mm=[r for c,r in sockets.values()],planar=planar,gray=gray)

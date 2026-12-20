"""AGE V11 adult labial contour, mandibular profile and four independent keys.

Input uses the two V10 studio adult charts. Displacements are in the original
head's local millimetres. The motion prefix, UV seams and face order do not
change. Left and right refer to the character, facing the camera.
"""
from copy import deepcopy
from io import BytesIO
import numpy as np
from PIL import Image

from face_v6_model import surface_component,rotate
from face_v8_topology import geometric
from face_v10_motion import NAMES
from face_v10_check import readback
from nose_portrait import png
from nose_v5_mesh import parse,channel,repack
from nose_views import CENTRES
from surface import normalize,smooth
from verify import require

EXTRA=('corner_left','corner_right','upper_lip_raise','lower_lip_drop')
BEATS=dict(zip(EXTRA,(8.50,9.30,10.10,10.90)))


def g(x,s):
    return np.exp(-(x/s)**2)


def support(p,skin):
    x,y,z=p.T
    a=abs(x)
    u=y-p[520,1]
    front=skin*smooth(-19.,-7.,z+.012*x*x)*smooth(37.,21.,a)
    cushion=front*smooth(16.,8.,abs(u))*smooth(-18.,-23.,y)
    return x,a,u,front,cushion


def profile(p,skin,actor):
    """A continuous field through both banks of contact. Preserve their order."""
    x,a,u,front,zone=support(p,skin)
    y,z=p[:,1],p[:,2]
    female=actor=='f1'
    # Raise the philtrum/labial interval while moving the lower lip back.
    # A gentle central bulge turns the seam onto the underside of the upper lip.
    cupid=.21*g(a-6.,3.4)-.11*g(a,3.)+.24*g(a-19.,4.8)
    dx=zone*x*(-.033 if female else -.005)
    # Compress the lumen only near the contact line and avoid offsetting
    # the two sides independently on the last transition into each corner.
    seal=.62*u*smooth(5.2,1.55,abs(u))*smooth(24.,19.,a)
    dy=zone*((1.22 if female else .42)+cupid*g(u-.6,6.)-seal)
    dz=zone*g(a,17.)*((1.52 if female else -1.04)*g(u-3.8,5.5)
                          -(2.23 if female else 1.85)*g(u+6.8,5.2))
    dz+=zone*((.52 if female else .02)*g(u,2.3)*g(a,9.)+.24*g(a-5.,2.8)*g(u-5.,3.1))
    # Soften the mental fold and balance chin projection and mandibular width.
    jaw=skin*smooth(-112.,-58.,z)*smooth(74.,49.,a)*smooth(-99.,-77.,y)*smooth(-36.,-54.,y)
    dx+=jaw*x*(.046 if female else .002)
    dy-=jaw*(.18 if female else 1.21)*smooth(-45.,-70.,y)
    pad=jaw*g(a,27.)*smooth(-42.,-13.,z)
    dz-=pad*(3.32*g(y+61.,13.) if female else 1.31*g(y+54.,9.))
    dz+=front*g(a,15.)*g(u+13.,3.6)*(.50 if female else -.56)
    return np.stack((dx,dy,dz),axis=1)


def controls(p,skin,jaw):
    x,a,u,front,zone=support(p,skin)
    # Both lip banks move together at a corner. The upper/lower split is
    # identified by the authored jaw motion, not a horizontal plane.
    for side in (1.,-1.):
        pull=front*g(x-21.*side,12.)*g(u-1.,10.)*smooth(-2.,11.,side*x)
        yield pull[:,None]*[1.72*side,3.22,-1.36]
    top=smooth(-9.,-2.,jaw[:,1])
    lift=zone*top*g(a,14.)
    drop=zone*(1.-top)*g(a,15.)
    yield np.c_[x*.025*lift,lift*3.2,lift*.33]
    yield np.c_[x*.017*drop,-3.35*drop,drop*.35]


def coat(doc,buf,p,skin,uv,rgb,actor):
    """Attenuate the wet specular inside the narrow contact trough."""
    x,a,u,front,zone=support(p,skin)
    sheet=zone*smooth(-11.,-4.,p[:,2]+.014*x*x)
    arch=.99*g(a-5.,3.45)-.46*g(a,3.)
    curve=arch-.51*g(a-12.,4.)
    groove=1.-.074*(.5+.5*np.cos(3.4*x+.87*np.sin(1.2*x)+.24*u))**4
    damp=sheet*g(a,23.)*smooth(12.,6.,abs(u))
    lip=sheet*smooth(10.,7.,abs(u))*smooth(24.,18.,a)
    # V10's lower bank picked up the colour of the studio lights because
    # its surface points nearly straight at the upper softbox.
    inside=sheet*g(u-curve,1.35)
    red=np.array([1.,1.21,1.19]) if actor=='f1' else np.array([1.04,1.09,1.15])
    rgb*=1.+lip[:,None]*(red-1.)
    rgb*=1.-(damp*(1.-groove)+.45*inside)[:,None]
    # Six upper and six lower incisors. Soft chroma, darker near roots.
    teeth=(abs(uv[:,0]-.895)<.018)&(abs(uv[:,1]-.045)<.018)
    tongue=(abs(uv[:,0]-.945)<.018)&(abs(uv[:,1]-.045)<.018)
    require(teeth.sum()==3564 and tongue.sum()==392,'Unregistered dental islands')
    enamel=teeth&(rgb[:,1]>.10)
    rgb[enamel]*=np.array([.91,.90,.86])*(1.-.21*smooth(3.,16.,a[enamel]))[:,None]
    rgb[tongue]*=[.76,.67,.65]
    # The mesh UV chart is shared by both V10 studio bases. The contact
    # strip crosses U=922..938 near V=529 on this 1024-pixel optical map.
    block=doc['bufferViews'][doc['images'][0]['bufferView']]
    offset=block['byteOffset']
    prior=np.array(Image.open(BytesIO(buf[offset:offset+block['byteLength']])))
    require(prior.shape==(1024,1024,4) and
            np.max(abs(uv[[468,493]]*1024.-[[922.7,529.2],[936.9,529.3]]))<.2,
            'Wrong V10 optical chart')
    orm=prior.copy()
    box=orm[493:566,913:954]
    v,t=np.indices(box.shape[:2],dtype=float)
    v+=493.5
    t+=913.5
    boundary=smooth(23.,16.,abs(v-529.2))
    contact=boundary*smooth(920.,923.,t)*smooth(940.,936.,t)
    lower=boundary*g(t-942.,2.35)
    for i,desired in enumerate([135.,246.,15.,42.]):
        updated=box[:,:,i]*(1.-contact)+desired*contact
        if i==1:
            updated-=lower*12.
        box[:,:,i]=np.clip(np.rint(updated),0,255)
    data=png(orm)
    block.update(byteOffset=len(buf),byteLength=len(data))
    return buf+data,int((orm!=prior).any(2).sum())


def seam_normal(n,zone,uv):
    """Suppress grazing reflections inside the trough with a bent normal.

    The opposing vermilion bank occludes the upper hemisphere seen by the
    inner lower lip. Limit the adjustment to the registered junction.
    """
    chart=uv[:,0]*1024.
    edge=zone*smooth(932.,935.5,chart)*smooth(940.,937.,chart)
    edge*=smooth(0.,.74,n[:,1])*smooth(-.26,.18,n[:,2])
    idx=edge>0.
    out=n.copy()
    out[idx,2]+=1.8*edge[idx]
    out[idx]=normalize(out[idx])
    return out


def extend(doc,buf,out,tr):
    mesh=doc['meshes'][0]
    prim=mesh['primitives'][0]
    for name in EXTRA:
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
    require(r['input']==w['input'] and abs(times[-1]-8.1)<1.e-5 and
            not values[-1].any(),'Unexpected V10 timeline')
    extra=np.array([[at,at+.4] for at in BEATS.values()]).ravel()
    keys=np.zeros((len(times)+len(extra),len(NAMES)+len(EXTRA)),dtype='<f4')
    keys[:len(times),:len(NAMES)]=values
    keys[len(times)::2,len(NAMES):]=np.eye(len(EXTRA))
    out[r['input']]=np.r_[times,extra].astype('<f4')[:,None]
    rot=channel(doc,buf,r['output'])
    out[r['output']]=np.vstack([rot,np.tile(rot[-1],(len(extra),1))])
    out[w['output']]=keys.reshape(-1,1)


def bake(blob:bytes,actor:str):
    p,moves,f,tr=readback(blob,actor)
    doc,buf=parse(blob)
    pr=doc['meshes'][0]['primitives'][0]
    a=pr['attributes']
    def read(idx):
        return channel(doc,buf,idx).astype(float)
    require(actor in ('f1','m1') and len(p)=={'f1':115680,'m1':111308}[actor],
            'Only the registered V10 adult bare heads are supported')
    skin,unique,weld=surface_component(p,f,520)
    color=read(a['COLOR_0'])
    n=read(a['NORMAL'])
    uv=read(a['TEXCOORD_0'])
    buf,painted=coat(doc,buf,p,skin,uv,color,actor)
    neutral=p+profile(p,skin,actor)
    _,ax,_,_,zone=support(p,skin)
    plus=list(controls(p,skin,moves[0]))
    actions=np.array([*moves,*plus])
    # Open the upper bank over the incisal arc. Keep the maxilla fixed.
    top=smooth(-9.,-2.,moves[0,:,1])
    arc=zone*top*g(ax,14.)
    actions[0,:,1]+=arc*(1.33 if actor=='f1' else .4)
    actions[1,:,1]+=arc*.69
    # Restore normals from the welded geometric change for each key.
    origin=np.array(CENTRES[actor])*1000.
    old=geometric(p,f,weld,unique)
    new=seam_normal(rotate(old,geometric(neutral,f,weld,unique),n),zone,uv)
    # Preserve every normal outside the modified area, including eyeballs
    # and accessory normals whose V10 values have already been quantized.
    live=skin&(p[:,1]<-15.)&(p[:,1]>-106.)
    new[~live]=n[~live]
    out={a['POSITION']:((neutral+origin)*.001).astype('<f4'),
         a['NORMAL']:new.astype('<f4'),a['COLOR_0']:np.clip(color,.001,1.).astype('<f4')}
    extend(doc,buf,out,tr)
    for i,(delta,target) in enumerate(zip(actions,pr['targets'])):
        if i<len(moves):
            before=geometric(p+moves[i],f,weld,unique)
            source=normalize(n+read(target['NORMAL']))
        else:
            before=old
            source=n
        after=geometric(neutral+delta,f,weld,unique)
        shade=seam_normal(rotate(before,after,source),zone,uv)
        if i<len(moves):
            shade[~live]=(n+read(target['NORMAL']))[~live]
        else:
            shade[~live]=n[~live]
        out[target['POSITION']]=(delta*.001).astype('<f4')
        out[target['NORMAL']]=(shade-new).astype('<f4')
    require(all(np.isfinite(v).all() for v in out.values()),'Nonfinite lip bake')
    doc['asset']['copyright']+=' AGE V11 labial and mental profile. Four independent motion controls.'
    stats=dict(extra=BEATS,orm_changed=painted,changed_rows=int((neutral!=p).any(1).sum()),
               landmarks_mm={str(i):(neutral[i]-p[i]).tolist() for i in (468,493,495,520,5622,16432)})
    return repack(doc,buf,out),stats

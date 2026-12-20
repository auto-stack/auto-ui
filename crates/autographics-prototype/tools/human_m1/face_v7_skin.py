"""Build the close-up material in model UV coordinates, independent of the view."""
from io import BytesIO

import numpy as np
from PIL import Image
from scipy.ndimage import gaussian_filter
from scipy.spatial import cKDTree

from face_v7_oral import zones
from nose_portrait import png
from surface import smooth
from verify import require


def build(m,strength):
    doc,buf=m.doc,m.buffer
    block=doc["bufferViews"][doc["images"][0]["bufferView"]]
    b=block["byteOffset"]
    orm=np.array(Image.open(BytesIO(buf[b:b+block["byteLength"]])))
    require(orm.shape==(1024,1024,4) and orm.dtype==np.uint8,"Expected V6 ORM")
    x,y,z,a=m.x,m.y,m.z,m.a
    u,t,arch,visible,lip=zones(m)
    uv=m.facial_uv
    active=m.head*smooth(65.,47.,a)*smooth(-67.,-45.,y)*smooth(73.,45.,y)*smooth(-34.,-20.,z)
    # Retain the nasal cavity's individually calibrated visibility and thickness.
    nose=smooth(24.,18.,a)*smooth(-24.,-17.,y)*smooth(28.,15.,y)
    active*=1.-nose
    active*=smooth(.02,.20,m.rest_colors[:,0])
    lash=np.exp(-((a-31.)/16.)**4-((y-30.)/10.)**2)
    skin=active*(1.-.47*lash)
    fields=np.column_stack([skin,lip*active,lash*active,active*arch,active*u,active*x,active])
    good=(uv[:,0]>.756)&(uv[:,0]<.971)&(uv[:,1]>.345)&(uv[:,1]<.693)&m.head
    xy=uv[good]*1024.-.5
    keep=active[good]>.0001
    require(keep.sum()>800,"Missing facial chart")
    lo=np.maximum(0,np.floor(xy[keep].min(0)-4).astype(int))
    hi=np.minimum(1024,np.ceil(xy[keep].max(0)+5).astype(int))
    a0,b0=lo
    a1,b1=hi
    q=np.indices((b1-b0,a1-a0))[::-1].reshape(2,-1).T+lo
    dist,idx=cKDTree(xy).query(q,k=6)
    w=np.exp(-.61*dist**2)
    values=np.einsum('ij,ijk->ik',w,fields[good][idx])/np.maximum(.22,w.sum(1))[:,None]
    v=gaussian_filter(values.reshape(b1-b0,a1-a0,-1),(.68,.68,0.))
    s,l,eye,peak,dy,dx,mask=v.transpose(2,0,1)
    area=orm[b0:b1,a0:a1].astype(float)/255.
    weight=strength*mask
    # ORM.b is optical thickness in AGE's dielectric close-up path.
    aim=np.stack([1.-.045*eye-.045*l,.89-.26*l-.035*eye,.12+.29*l+.13*eye,
                  .78-.15*eye+.07*l],axis=2)
    area+=(aim-area)*weight[:,:,None]
    orm[b0:b1,a0:a1]=np.rint(255.*area.clip(0,1)).astype('u1')
    # 2K albedo. Use signed local coordinates to follow individual lip
    # furrows and the Cupid arc. Break repetition in the 32x pore tile.
    pigment=np.full((2048,2048,4),255,dtype=np.uint8)
    from scipy.ndimage import zoom
    def larger(data):
        return zoom(data,2.,order=1,grid_mode=True,mode="nearest")
    X=larger(dx/np.maximum(.015,mask))
    U=larger(dy/np.maximum(.015,mask))
    rng=np.random.default_rng(17713 if m.actor=="m1" else 17737)
    noise=rng.normal(size=X.shape)
    phase=3.15*X+.54*np.sin(.91*X)+.19*U*np.sin(.56*X)+.20*noise
    groove=(.5+.5*np.sin(phase))**6
    wrinkle=(.5+.5*np.sin(5.87*X-.22*U+.54*np.sin(X)+.22*noise))**7
    grain=1.5*noise+4.*gaussian_filter(noise,.9)
    dark=larger(s)*(3.1+grain)+larger(l)*(6.+18.*groove+10.*wrinkle)+larger(eye)*1.4
    atten=np.rint(np.clip(dark*strength,0,60)).astype('u1')
    pigment[2*b0:2*b1,2*a0:2*a1,:3]-=atten[:,:,None]
    return png(orm),png(pigment),dict(affected_texels=int((weight>.05).sum()),pigment_texels=int((atten>0).sum()),
            mean_roughness=float(.78*np.mean(area[:,:,1][weight>.2])),normal_tile=32)


def apply(doc,raw,layers):
    for i,data in enumerate(layers[:2]):
        index=len(doc["bufferViews"])
        if i==0:
            index=doc["images"][0]["bufferView"]
        else:
            doc["bufferViews"].append({})
            doc["images"].append(dict(name="age_v7_vermilion_2k",bufferView=index,mimeType="image/png"))
            doc["textures"].append(dict(source=len(doc["images"])-1))
            doc["materials"][0]["pbrMetallicRoughness"]["baseColorTexture"]=dict(index=len(doc["textures"])-1)
        doc["bufferViews"][index].update(buffer=0,byteOffset=len(raw),byteLength=len(data))
        raw=raw+data
    return raw

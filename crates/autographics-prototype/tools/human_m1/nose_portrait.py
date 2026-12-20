"""AGE near-skin material baked from local geometry. No photographed textures."""
from functools import lru_cache
import json
import struct

import numpy as np
from scipy.ndimage import gaussian_filter
from scipy.spatial import cKDTree

from nose_skin import _surfel_ao, _orm, _encode_orm, SIDE
from nose_soft import _attribute
from surface import normals, normalize, smooth
from verify import require


@lru_cache(maxsize=8)
def micro_normal(seed):
    """Periodic pore height field differentiated across the wrap seam."""
    require(type(seed) is int and 0<=seed<2**32,"Invalid pore seed")
    rng=np.random.default_rng(seed)
    size=256
    points=rng.uniform(-1,1,(size,size))
    ridges=gaussian_filter(points,(1.25,.64),mode="wrap")
    seeds=rng.random((size,size))<.034
    pits=gaussian_filter(seeds*rng.uniform(.6,1.45,seeds.shape),.86,mode="wrap")
    h=.14*points+.38*ridges-.93*pits
    def slope(axis):
        d=np.roll(h,1,axis=axis)-np.roll(h,-1,axis=axis)
        return d*.66
    xyz=normalize(np.stack([slope(1),slope(0),np.ones_like(h)],2).reshape(-1,3))
    rgba=np.full((size,size,4),255,dtype=np.uint8)
    rgba[:,:,:3]=np.rint((xyz.reshape(size,size,3)*.5+.5)*255.).astype('u1')
    rgba.setflags(write=False)
    return rgba


def png(a):
    """Encode linear texture data, including the periodic normal tile."""
    require(a.ndim==3 and a.shape[2]==4 and a.dtype==np.uint8 and min(a.shape)>0,"Expected RGBA8")
    if a.shape==(SIDE,SIDE,4):
        return _encode_orm(a)
    import zlib
    def chunk(code,data):
        return struct.pack(">I",len(data))+code+data+struct.pack(">I",zlib.crc32(code+data))
    height,width,_=a.shape
    header=struct.pack(">IIBBBBB",width,height,8,6,0,0,0)
    scanlines=np.zeros((height,1+4*width),dtype='u1')
    scanlines[:,1:]=a.reshape(height,-1)
    return (bytes.fromhex("89504e470d0a1a0a")+chunk(b"IHDR",header)+
            chunk(b"IDAT",zlib.compress(scanlines.tobytes(),6))+chunk(b"IEND",b""))


def encode(doc,data):
    doc["buffers"][0]["byteLength"]=len(data)
    s=json.dumps(doc,ensure_ascii=True,separators=(",",":"),allow_nan=False).encode("ascii")
    s+=b" "*(-len(s)%4)
    return (struct.pack("<4sIIII",b"glTF",2,28+len(s)+len(data),len(s),0x4e4f534a)+s+
            struct.pack("<II",len(data),0x004e4942)+data)


def portrait(chart,delta,blob,controls):
    """Replace V3's diagnostic ORM. Preserve geometry, UVs and animation streams."""
    seed,detail,strength,thin=(controls[k] for k in ("seed","detail","strength","transmission"))
    require(all(type(x) in (int,float) and 0<=x<=1 for x in (detail,strength,thin)),"Bad optical control")
    length=struct.unpack_from("<I",blob,12)[0]
    doc=json.loads(blob[20:20+length])
    views=doc["bufferViews"]
    require(len(doc.get("images",[]))==1 and doc["images"][0]["bufferView"]==len(views)-1 and
            doc["images"][0]["name"]=="nose_orm_scatter","Expected a V3 nasal material")
    block=views.pop()
    data=bytearray(blob[28+length:28+length+block["byteOffset"]])
    prim=doc["meshes"][0]["primitives"][0]
    uv_index=doc["accessors"][prim["attributes"]["TEXCOORD_0"]]["bufferView"]
    uv=np.frombuffer(chart.bin,"<f4",views[uv_index]["byteLength"]//4,
                     views[uv_index]["byteOffset"]).reshape(-1,2)[chart.rows]
    p=chart.p+delta
    x,y,z=p.T
    # Limit the optical material to the neutral nose, including the lining.
    # Primary facial island is isolated from eye, mouth and garment UVs.
    good=(uv[:,0]>.83)&(uv[:,0]<.91)&(uv[:,1]>.46)&(uv[:,1]<.57)
    mask=chart.locked*smooth(24.,18.,abs(x))*smooth(-16.,-11.,y)*smooth(24.,14.,y)
    mask*=good[chart.unique]
    lining=chart.interior
    hole=chart.indices["lip"]
    width=np.linalg.norm(p[hole]-p[chart.indices["outer"]],axis=-1)
    distance,index=cKDTree(p[hole.ravel()]).query(p,k=3)
    w=np.exp(-(distance/3.)**2)
    thick=np.sum(width.ravel()[index]*w,axis=1)/np.maximum(w.sum(1),1.e-8)
    rim=np.exp(-(distance[:,0]/3.35)**2)
    wings=np.exp(-((abs(x)-15.)/4.8)**2-((y+7.)/5.4)**2-((z+12.7)/6.3)**2)
    optical=smooth(2.6,.53,thick)*rim
    translucence=(.79*optical+.30*wings)*thin*(1.-.94*lining)
    scattering=(.79+.15*rim+.07*wings)*(1.-.72*lining)
    ao=chart.diffuse(_surfel_ao(p,chart.tri,normals(p,chart.tri),mask>.01),5)
    sebum=smooth(-14.,-1.,z)*smooth(16.,7.,abs(x))
    values=np.stack([1.-mask*.43*ao,1.-.255*mask*sebum*(1.-lining),
                     mask*translucence,mask*strength*scattering],1)
    orm=png(_orm(uv[good],np.clip(values[chart.inv[good]],0.,1.)))
    images=[]
    for name,content in [("nose_visibility_roughness_thin_scatter",orm),
                         ("nose_detail_32x",png(micro_normal(seed)))]:
        images.append(dict(name=name,bufferView=len(views),mimeType="image/png"))
        views.append(dict(buffer=0,byteOffset=len(data),byteLength=len(content)))
        data.extend(content)
        data.extend(b"\0"*(-len(data)%4))
    doc.update(images=images,textures=[dict(source=0),dict(source=1,sampler=0)],
               samplers=[dict(wrapS=10497,wrapT=10497)])
    mat=doc["materials"][0]
    mat["normalTexture"]=dict(index=1,scale=detail)
    mat["extras"].update(age_skin_closeup_v1=True)
    require(mat["pbrMetallicRoughness"]["metallicFactor"]==0.,"Thin tissue requires nonmetallic surface")
    return encode(doc,data)

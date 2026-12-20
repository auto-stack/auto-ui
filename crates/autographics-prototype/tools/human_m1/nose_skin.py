"""Bake local visibility and dynamic AGE skin material on the M1 study GLB.

The smooth ambient field comes from adjacent surface elements. It is not
an image-space shadow and carries no view or source light information.
"""
import json
from numbers import Real
import struct
import zlib

import numpy as np
from scipy.ndimage import gaussian_filter
from scipy.sparse import eye
from scipy.spatial import cKDTree

from nose_scan import laplacian
from nose_views import CENTRES
from surface import normals, normalize, smooth

SIDE = 1024


def _surfel_ao(p, faces, n, active):
    """Approximate short-range occlusion by facing, area-weighted surfels.

    Surface elements are consolidated into 1 mm cells. This is a one-bounce
    form-factor estimate. It has no binary ray test or visibility guarantee.
    """
    t = p[faces]
    mid = t.mean(1)
    v = .5*np.cross(t[:, 1]-t[:, 0], t[:, 2]-t[:, 0])
    grid, group = np.unique(np.rint(mid), axis=0, return_inverse=True)
    group = group.ravel()
    vector = np.zeros_like(grid)
    np.add.at(vector, group, v)
    area = np.linalg.norm(vector, axis=1)
    centre = np.zeros_like(grid)
    weight = np.linalg.norm(v, axis=1)
    np.add.at(centre, group, mid*weight[:, None])
    centre /= np.maximum(np.bincount(group, weights=weight), 1.e-10)[:, None]
    ids = np.flatnonzero(active)
    result = np.zeros(len(p))
    pairs = cKDTree(p[ids]).sparse_distance_matrix(cKDTree(centre), 10., output_type="coo_matrix")
    for start in range(0, pairs.nnz, 100000):
        sl = slice(start, start+100000)
        i, j, d = ids[pairs.row[sl]], pairs.col[sl], pairs.data[sl]
        delta = (centre[j]-p[i])/np.maximum(.01,d)[:,None]
        a = np.maximum((delta*n[i]).sum(1),0.)
        b = np.maximum(-(delta*vector[j]).sum(1),0.)
        f = a*b*smooth(10.,5.,d)/(np.pi*(d*d+.12)+area[j])
        result += np.bincount(i,weights=f,minlength=len(p))
    return np.clip(result,0.,1.)


def _orm(uv, values):
    """Interpolate (AO, roughness, metallic, scatter) into the existing HM08 UVs.

    Unused texels are neutral. Restrict support to a few texels by including
    the surrounding unedited vertices in the interpolation.
    """
    neutral = [1.,1.,0.,0.]
    out = np.full((SIDE, SIDE, 4), [255,255,0,0], np.uint8)
    xy = uv*SIDE-.5
    lo = np.maximum(0,np.floor(xy.min(0)).astype(int)-3)
    hi = np.minimum(SIDE,np.ceil(xy.max(0)).astype(int)+4)
    a,b = lo
    c,d = hi
    query = np.indices((d-b,c-a))[::-1].reshape(2,-1).T+lo
    distance,indices = cKDTree(xy).query(query,k=6)
    weights = np.exp(-.9*distance**2)
    field = np.sum((values[indices]-neutral)*weights[:,:,None],axis=1)
    field = field/np.maximum(weights.sum(1),.16)[:,None]+neutral
    field = gaussian_filter(field.reshape(d-b,c-a,4),(.56,.56,0.),mode="nearest")
    out[b:d,a:c] = np.clip(np.rint(field*255.),0,255).astype('u1')
    return out


def _encode_orm(data):
    """Embed the generated binary material channels as a glTF linear PNG."""
    def chunk(key, value):
        return struct.pack(">I",len(value))+key+value+struct.pack(">I",zlib.crc32(key+value))
    header = struct.pack(">2I5B",SIDE,SIDE,8,6,0,0,0)
    packed = np.zeros((SIDE,SIDE*4+1),np.uint8)
    packed[:,1:] = data.reshape(SIDE,-1)
    return (b"\x89PNG\r\n\x1a\n"+chunk(b'IHDR',header)
            +chunk(b'IDAT',zlib.compress(packed.tobytes(),4))+chunk(b'IEND',b''))


def _material(doc,data,texture):
    index = len(doc["bufferViews"])
    doc["bufferViews"].append(dict(buffer=0,byteOffset=len(data),byteLength=len(texture)))
    data = bytes(data)+texture+b"\0"*(-len(texture)%4)
    doc["buffers"][0]["byteLength"] = len(data)
    doc["images"] = [dict(bufferView=index,mimeType="image/png",name="nose_orm_scatter")]
    doc["textures"] = [dict(source=0)]
    material = doc["materials"][0]
    material.setdefault("extras",{})["age_skin_scatter"] = True
    material["occlusionTexture"] = dict(index=0)
    material["pbrMetallicRoughness"]["metallicRoughnessTexture"] = dict(index=0)
    info = json.dumps(doc,ensure_ascii=True,separators=(",",":"),allow_nan=False).encode("ascii")
    info += b" "*(-len(info)%4)
    return (struct.pack("<4sIIII", b"glTF",2,28+len(info)+len(data),len(info),0x4e4f534a)+info
            +struct.pack("<II",len(data),0x004e4942)+data)


def apply(blob:bytes,key:str,amount:float=1.) -> bytes:
    """Rebuild only RGB, shading normals and the local AGE ORM on neutral M1 clay."""
    if key not in CENTRES or isinstance(amount,bool) or not isinstance(amount,Real) or not 0.<=amount<=1.:
        raise ValueError("Expected an adult M1 actor and 0..1 skin amount")
    if amount==0.:
        return blob
    magic,version,total,length,kind = struct.unpack_from("<4sIIII",blob)
    if (magic,version,total,kind)!=(b"glTF",2,len(blob),0x4e4f534a):
        raise ValueError("Invalid glTF header")
    doc = json.loads(blob[20:20+length])
    if doc.get("textures") or doc.get("images") or len(doc["materials"])!=1:
        raise ValueError("Expected untextured M1 diagnostic clay")
    data = bytearray(blob[28+length:])
    prim, = doc["meshes"][0]["primitives"]
    def attr(index, width=3):
        spec = doc["accessors"][index]
        block = doc["bufferViews"][spec["bufferView"]]
        if spec["componentType"]!=(5125 if width==1 else 5126) or block.get("byteStride") or (
            spec["type"] != {1:"SCALAR",2:"VEC2",3:"VEC3"}[width]):
            raise ValueError("Expected packed M1 mesh")
        return np.frombuffer(data,"<u4" if width==1 else "<f4",width*spec["count"],
                             block.get("byteOffset",0)+spec.get("byteOffset",0)).reshape(-1,width)
    stream = prim["attributes"]
    tri = attr(prim["indices"],1).reshape(-1,3)
    all_p = 1000.*(attr(stream["POSITION"]).astype(float)-CENTRES[key])
    x,y,z = all_p.T
    uv = attr(stream["TEXCOORD_0"],2)
    u,v = uv.T
    # Limit the field to the facial UV island and omit mobile eyelid vertices.
    active = ((abs(x)<30.) & (y>-23.) & (y<27.) & (z>-14.) & (u>.83) & (u<.91)
              & (v>.46) & (v<.57) & ~(attr(prim["targets"][2]["POSITION"])!=0).any(1))
    if active.sum()<2000:
        raise ValueError("Incompatible HM08 nasal chart")
    tris = tri[active[tri].any(1)]
    rows = np.unique(tris)
    p,unique,inv = np.unique(all_p[rows],axis=0,return_index=True,return_inverse=True)
    inv = inv.ravel()
    faces = inv[np.searchsorted(rows,tris)]
    x,y,z = p.T
    mask = (smooth(24.,18.,abs(x))*smooth(-20.,-14.,y)*smooth(22.,12.,y)
            *smooth(-10.,-3.,z)*active[rows[unique]])
    edit = mask[inv]>0
    ids = rows[edit]
    strength = amount*mask
    geometry = normals(p,faces)
    M = eye(len(p),format="csr")-laplacian(p,faces)
    ao = _surfel_ao(p,faces,geometry,mask>0.)
    def diffuse(field,steps):
        for _ in range(steps):
            field = field+.52*(M@field-field)
        return field
    ao = diffuse(ao,5)
    colors = attr(stream["COLOR_0"])
    base = colors[rows[unique]].astype(float)
    # Diffuse the old high-frequency rim band and restore some indirect
    # bounce inside the sealed cavity before factoring in local occlusion.
    lining = smooth(.38,.035,base[:,0])
    target = diffuse(base,19)
    target += (.042*lining**1.8)[:,None]
    target *= (1.-.33*ao)[:,None]
    mixed = base+strength[:,None]*(target-base)
    colors[ids] = mixed[inv[edit]]
    # Blend toward a broader lobe near the nostril edge. Keep the original
    # cavity's bent normals so the closed rear wall cannot catch a full key.
    n = attr(stream["NORMAL"])
    original = n[rows[unique]].astype(float)
    for morph in [None,*prim["targets"]]:
        delta = None if morph is None else attr(morph["NORMAL"])
        before = original if delta is None else original+delta[rows[unique]]
        target = normalize(diffuse(before,12))
        gain = strength*(.37+.56*lining)
        after = normalize(before+gain[:,None]*(target-before))[inv[edit]]
        if delta is None:
            n[ids] = after
        else:
            delta[ids] = after-n[ids]
    exposed = strength*(1.-lining)
    # Reduce roughness chiefly on the T-zone, leaving the lateral rim
    # matte even when a grazing highlight crosses its lower edge.
    sheen = smooth(-1.,14.,z)*smooth(16.,6.,abs(x))
    values = np.column_stack([1.-.47*ao*strength,1.-exposed*sheen*(.22-.11*ao),
                              np.zeros(len(p)),.82*exposed])
    texture = _encode_orm(_orm(uv[rows],values[inv]))
    return _material(doc,data,texture)

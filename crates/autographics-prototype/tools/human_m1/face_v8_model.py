"""Adaptive V8 head bake. No scan, code or script executes in the AGE runtime."""
from copy import deepcopy
from pathlib import Path

import numpy as np
from face_v6_model import rotate
from face_v8_base import Head
from face_v8_eyes import eyes,extras
from face_v8_skin import material,ISLANDS
from face_v8_tissue import sculpt,settle_brows
from face_v8_topology import Grid,geometric
from mv_measure import read_json
from nose_v5_mesh import parse,repack,channel
from surface import normals,normalize
from verify import require

PRIOR=Path(__file__).with_name("face_v8.at")


def preset(actor):
    return read_json(PRIOR)["controls"][actor]


def check(c):
    limits=read_json(PRIOR)["bounds"]
    require(set(c)==set(limits),"Missing face controls")
    for k,(lo,hi) in limits.items():
        require(type(c[k]) in (int,float) and lo<=c[k]<=hi,"Invalid "+k)


def blink_channel(doc,buf,streams):
    mesh=doc["meshes"][0]
    t=mesh["primitives"][0]["targets"]
    added={}
    for key,index in t[0].items():
        acc=deepcopy(doc["accessors"][index])
        acc["bufferView"]=len(doc["bufferViews"])
        doc["bufferViews"].append(dict(buffer=0,byteOffset=0,byteLength=0))
        added[key]=len(doc["accessors"])
        doc["accessors"].append(acc)
    t.append(added)
    mesh["weights"].append(0.)
    mesh["extras"]["targetNames"].append("blink")
    r,w=doc["animations"][0]["samplers"]
    ti=r["input"]
    require(ti==w["input"],"V7 common time track")
    old=channel(doc,buf,ti).flatten()
    times=np.sort(np.r_[old,[2.29,2.54]]).astype("<f4")
    def interpolate(idx,n):
        values=channel(doc,buf,idx).reshape(len(old),n)
        return np.stack([np.interp(times,old,v) for v in values.T],axis=1)
    streams[ti]=times[:,None]
    streams[r["output"]]=interpolate(r["output"],4).astype("<f4")
    # Leave the time and value of every old facial key unchanged. Insert
    # two interpolated keys bracketing the previously neutral 2.4s key.
    blink=np.isclose(times,2.4,atol=1.e-6).astype(float)
    require(blink.sum()==1,"Missing blink key")
    streams[w["output"]]=np.c_[interpolate(w["output"],3),blink].astype("<f4").reshape(-1,1)
    return t


def bake(m,c,optical=True):
    check(c)
    doc,raw=parse(m.blob)
    streams={}
    grid=Grid(m)
    if optical:
        raw,uv,mat=material(m,doc,raw)
    else:
        uv,mat=m.facial_uv,{}
    ed,es,blink,color,eye_stats=eyes(m)
    skin,j,s,color=sculpt(m,c,color)
    p=settle_brows(m,m.p+ed+skin)
    if m.actor=="m1":
        # Reduce the inherited V7 smile near the inner corner, where the
        # combination of compression and lid rotation inverts a narrow fold.
        f=np.exp(-((m.a-19.)/6.)**2-((m.y-37.)/6.)**2-((m.z+15.)/9.)**2)
        es-=.40*(f*m.head)[:,None]*(m.moves[1]+es)
    deltas=[m.moves[0]+j,m.moves[1]+s+es,m.moves[2],blink]
    deltas=[settle_brows(m,p+d)-p for d in deltas]
    v,tri,rgb,*motion=extras(m,ed,es,blink)
    v[:,0]+=c["orbital"]*np.sign(v[:,0])
    # Attach ribbons to the same source lid path. Cranial sculpt does not
    # affect the lid ring, and jaw and gaze effects are inherited separately.
    targets=blink_channel(doc,raw,streams)
    a=m.attr
    origin=m.origin
    pos=grid.shape(p)
    offset=len(pos)
    faces=np.vstack([grid.faces,tri+offset])
    streams[m.prim["indices"]]=faces.astype("<u4").reshape(-1,1)
    streams[a["POSITION"]]=((np.vstack([pos,v])+origin)*.001).astype("<f4")
    streams[a["COLOR_0"]]=np.vstack([grid.extend(color),rgb]).clip(.001,1.).astype("<f4")
    streams[a["TEXCOORD_0"]]=np.vstack([grid.extend(uv),np.tile(ISLANDS["detail"][:2],(len(v),1))]).astype("<f4")
    joints=channel(m.doc,m.buffer,a["JOINTS_0"])
    require(np.all(joints==[0,1,0,0]),"Expected chest and head influences")
    streams[a["JOINTS_0"]]=np.tile(joints[0],(offset+len(v),1))
    streams[a["WEIGHTS_0"]]=np.vstack([grid.extend(m.read(a["WEIGHTS_0"])),
                                      np.tile([0.,1.,0.,0.],(len(v),1))]).astype("<f4")
    old=m.read(a["NORMAL"])
    ref=geometric(m.p,m.f,m.weld,m.unique)
    def shade(base,source,after,detail):
        ns=rotate(source,geometric(after,m.f,m.weld,m.unique),base)
        corrected=normalize(grid.extend(ns))
        return np.vstack([corrected,normals(detail,tri)])
    n=shade(old,ref,p,v)
    require(np.allclose(np.linalg.norm(n,axis=1),1.,atol=1.e-5),"Zero normal in V8 surface")
    streams[a["NORMAL"]]=n.astype("<f4")
    for i,(target,move,dv) in enumerate(zip(targets,deltas,motion)):
        if i==2:
            dp=grid.extend(move)
            dn=np.vstack([grid.extend(m.read(target["NORMAL"])),np.zeros_like(v)])
        else:
            dp=grid.shape(p+move)-pos
            previous=geometric(m.p+m.moves[i],m.f,m.weld,m.unique) if i<2 else ref
            ns=old+m.read(target["NORMAL"]) if i<2 else old
            dn=shade(ns,previous,p+move,v+dv)-n
        streams[target["POSITION"]]=(np.vstack([dp,dv])*.001).astype("<f4")
        streams[target["NORMAL"]]=dn.astype("<f4")
    require(all(np.isfinite(x).all() for x in streams.values()),"Invalid V8 output")
    doc["asset"]["copyright"]+=" AGE Face V8. Adaptive facial surface, blink, eyelids, tear meniscus, lashes, incisor contours and regional optics."
    stats=dict(topology=grid.stats,eyes=eye_stats,skin=mat,detail_rows=len(v),detail_faces=len(tri),
               vertices=offset+len(v),triangles=len(faces),source_rows=len(m.p))
    return repack(doc,raw,streams),stats

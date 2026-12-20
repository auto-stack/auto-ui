"""Rebuild closed alar and vestibular strips directly on V4's skinned GLB.

Each support loop intersects both half-edges of each original strip quad.
The inherited seam / shape keys / skeleton remain addressable. Only the
annuli are retriangulated. All coordinates in the local chart are in mm.
"""
import struct
import json

import numpy as np
from scipy.sparse.csgraph import connected_components,dijkstra

from nose_anatomy import LIMITS
from nose_portrait import encode
from nose_v5_basis import K
from surface import normalize,smooth,normals
from verify import require

CREDIT="AGE Nose V5. Local residual dictionary, nasal sill, alar roll, vestibular support and recess remeshing."
# Relative to lip. The outer guide is -1, vestibule ends at 6.
CUTS=(-.875,-.375,.125,.625,1.375,2.375,3.625,5.375)
DEFAULTS=dict(roll=.13,throat=.23,sill=.14,pocket=.22)
BOUNDS=dict(roll=(0.,.32),throat=(0.,.52),sill=(-.4,.45),pocket=(0.,.6))


def lip_cycle(chart,graph,seeds):
    """Recover each subdivided coarse edge by its earliest bisecting vertex."""
    dist=dijkstra(graph,directed=False,indices=seeds)
    stride=int(dist[0,seeds[1]])
    require(stride in (4,8),"Unexpected V4 subdivision")
    def bisect(a,b,left,right):
        if left[b]==1:
            return [a]
        half=left[b]/2
        choices=np.flatnonzero((left==half)&(right==half))
        require(len(choices)>0,"Broken ring")
        v=choices[np.argmin(chart.rows[chart.unique[choices]])]
        d=dijkstra(graph,directed=False,indices=v)
        return bisect(a,v,left,d)+bisect(v,b,d,right)
    ring=[]
    for j in range(len(seeds)):
        k=(j+1)%len(seeds)
        ring.extend(bisect(seeds[j],seeds[k],dist[j],dist[k]))
    require(len(set(ring))==len(ring)==12*stride,"Invalid aperture circuit")
    return np.array(ring),stride


def layers(chart):
    g=chart.average.copy()
    g.eliminate_zeros()
    g.data[:]=1.
    depth=np.full(len(chart.p),-30.)
    circuits=[]
    for side in range(2):
        ring,stride=lip_cycle(chart,g,chart.indices["lip"][side])
        circuits.append(ring)
        # Cut the graph at the lip. Only the component containing the old
        # closed cap is positive. This avoids leakage between close surfaces.
        keep=np.ones(len(chart.p))
        keep[ring]=0.
        cut=g.multiply(keep[:,None]).multiply(keep[None,:]).tocsr()
        cut.eliminate_zeros()
        _,cc=connected_components(cut,directed=False)
        inside=cc==cc[chart.indices["cap"][side,0]]
        d=dijkstra(g,directed=False,indices=ring,min_only=True)
        d[~inside]*=-1.
        require(all(np.all(d[chart.indices[k][side]]==v*stride) for k,v in
                    (("outer",-1),("lip",0),("wall",6))),"Cavity misregistration")
        bins=np.bincount((d[(d>=-stride)&(d<=6*stride)]+stride).astype(int))
        require(np.all(bins==len(ring)) and len(bins)==7*stride+1,"Irregular annulus")
        depth=np.maximum(depth,d/stride)
    return depth,np.stack(circuits),stride


def split_faces(tri,level,stride,original_count,cuts=CUTS):
    """Remesh selected annuli. Each touched triangle has exactly two crossing edges."""
    start=np.unique(np.floor(np.asarray(cuts)*stride).astype(int))
    require(len(start)==len(cuts) and np.all(np.diff(start)>1),"Overlapping cuts")
    h=np.rint(level*stride).astype(int)
    t=h[tri]
    a,b=t.min(1),t.max(1)
    active=(b==a+1)&np.isin(a,start)
    use=tri[active]
    # Orient i,j,k such that i is the single vertex at a different depth.
    z=h[use]
    tip=(z!=np.roll(z,1,axis=1))&(z!=np.roll(z,-1,axis=1))
    require(len(use)>0 and (tip.sum(1)==1).all(),"Invalid split strip")
    i,j,k=np.take_along_axis(use,(tip.argmax(1)[:,None]+np.arange(3))%3,axis=1).T
    edges=np.vstack([np.c_[i,j],np.c_[i,k]])
    edge,inv,count=np.unique(np.sort(edges,axis=1),axis=0,return_inverse=True,return_counts=True)
    require(np.all(count==2),"Seam or unpaired edge in new support loop")
    r,s=inv.ravel().reshape(2,-1)+original_count
    require(np.unique(r).size>0 and np.all(r!=s),"Zero-length ring segment")
    # Validate one connected ring for each side at each new depth.
    from scipy.sparse import coo_matrix
    g=coo_matrix((np.ones(len(r)),(r-original_count,s-original_count)),shape=(len(edge),)*2)
    n,labels=connected_components(g,directed=False)
    require(n==len(cuts)*2 and np.all(np.bincount(labels)==24*stride) and
            np.all(np.bincount(np.r_[r,s]-original_count)==2),"Incomplete support loop")
    return tri[~active],edge,(i,j,k,r,s)


def stitch(base,streams,xyz):
    i,j,k,r,s=streams
    # Keep the shorter quad diagonal and the inherited face winding.
    short=np.sum((xyz[r]-xyz[k])**2,axis=1)<np.sum((xyz[j]-xyz[s])**2,axis=1)
    other=~short
    return np.vstack([base,np.c_[i,r,s],np.c_[r,j,k][short],np.c_[r,k,s][short],
                      np.c_[r,j,s][other],np.c_[j,k,s][other]])


def lining(x,level,centers,c):
    """Rolled alar margin, posterior sill, noncircular throat and recessed pocket."""
    require(set(c)==set(BOUNDS) and all(type(v) in (int,float) and BOUNDS[k][0]<=v<=BOUNDS[k][1]
                                        for k,v in c.items()),"Bad lining control")
    side=x[:,0]>=0.
    d=x-centers[side.astype(int)]
    radial=normalize(d*[1.,0.,1.])
    outer=smooth(-1.,3.,np.sign(x[:,0])*d[:,0])
    rear=smooth(.5,-3.2,d[:,2])
    def bump(t,w):
        return np.exp(-((level-t)/w)**2)
    # Taper the support to the old shell and the closed inner end.
    support=smooth(-1.6,-.48,level)*smooth(7.45,5.6,level)
    roll=c["roll"]*(.45+.55*outer)*bump(-.18,.76)
    arch=c["sill"]*rear*bump(.50,1.65)
    throat=c["throat"]*(.45+.55*outer)*bump(2.74,1.03)
    pocket=c["pocket"]*outer*bump(4.45,1.16)
    q=radial*(.52*roll-throat+pocket)[:,None]
    q[:,1]+=-roll+arch+.26*pocket
    q[:,2]+=.48*arch-.23*throat
    return q*support[:,None]


def parse(blob):
    size=struct.unpack_from("<I",blob,12)[0]
    return json.loads(blob[20:20+size]),blob[28+size:]


def channel(doc,buf,index):
    a=doc["accessors"][index]
    block=doc["bufferViews"][a["bufferView"]]
    require(not block.get("byteStride") and not a.get("byteOffset"),"Expected packed V4 GLB")
    return np.frombuffer(buf,{5126:"<f4",5125:"<u4",5121:"u1"}[a["componentType"]],
                         block["byteLength"]//{5121:1}.get(a["componentType"],4),
                         block.get("byteOffset",0)).reshape(a["count"],-1)


def repack(doc,data,streams):
    packed=bytearray()
    patches={}
    for key,values in streams.items():
        a=doc["accessors"][key]
        ref=a["bufferView"]
        require(ref not in patches,"Shared accessor buffer")
        a["count"]=len(values)
        if "min" in a:
            a.update(min=values.min(0).tolist(),max=values.max(0).tolist())
        patches[ref]=values.tobytes()
    for i,block in enumerate(doc["bufferViews"]):
        b=block.get("byteOffset",0)
        payload=patches.get(i,data[b:b+block["byteLength"]])
        block.update(byteOffset=len(packed),byteLength=len(payload))
        packed.extend(payload)
        packed.extend(b"\x00"*(-len(packed)%4))
    return encode(doc,packed)


class Patch:
    def __init__(self,chart,high):
        self.c,self.high=chart,high
        self.depth,self.rings,self.stride=layers(chart)
        p=chart.prim
        self.attr=p["attributes"]
        tri=channel(chart.doc,chart.bin,p["indices"]).astype(np.int64).reshape(-1,3)
        self.count=chart.doc["accessors"][self.attr["POSITION"]]["count"]
        level=np.full(self.count,-30.)
        level[chart.rows]=self.depth[chart.inv]
        self.base,self.edge,self.streams=split_faces(tri,level,self.stride,self.count)
        self.idx=np.full(self.count,-1,int)
        self.idx[chart.rows]=chart.inv
        require(np.min(self.idx[self.edge])>=0,"Split reached nonlocal vertex")
        self.level=level
        self.local_edge=self.idx[self.edge]
        self.new_level=level[self.edge].mean(1)
        self.neutral=channel(chart.doc,chart.bin,self.attr["POSITION"])
        self.original_tris=tri

    def delta(self,params):
        require(set(params)==set(LIMITS)|{"lining","residual"} and
                all(type(x) in (float,int) for x in params["residual"]),"Invalid V5 parameters")
        v=np.asarray(params["residual"],float)
        require(v.shape==(K,) and np.isfinite(v).all() and np.max(abs(v))<=2.5,"Bad residual")
        c=self.c
        q=c.offset({k:params[k] for k in LIMITS})+self.high.reshape(-1,K).dot(v).reshape(-1,3)
        require(np.linalg.norm(q,axis=1).max()<4.25,"Excessive deformation")
        return q

    def deform(self,params):
        c=self.c
        delta=self.delta(params)
        p=c.p+delta
        centers=p[self.rings].mean(1)
        profile=params["lining"]
        detail=lining(p,self.depth,centers,profile)
        mid=p[self.local_edge].mean(1)
        new=mid+lining(mid,self.new_level,centers,profile)
        require(np.isfinite(new).all(),"Invalid lining")
        return delta+detail,new

    def glb(self,params,skin=None):
        c=self.c
        delta,new=self.deform(params)
        doc,raw=parse(c.write_delta(delta,CREDIT))
        attrs=self.attr
        p=c.prim
        updated={}
        # Interpolate all attachment data on the same edges, including UVs,
        # joint weights, linear colors, action offsets and normal deltas.
        keys=[*attrs.values(),*(i for t in p["targets"] for i in t.values())]
        for i in keys:
            data=channel(doc,raw,i)
            if i==attrs["JOINTS_0"]:
                require(np.all(data[self.edge[:,0]]==data[self.edge[:,1]]),"Joint seam")
                extra=data[self.edge[:,0]]
            elif i==attrs["POSITION"]:
                extra=(new+c.tip)*.001
                # Recover the original head-space origin from the V4 stream.
                local=c.p[c.inv[0]]+c.tip
                extra=extra+self.neutral[c.rows[0]].astype(float)-local*.001
            else:
                extra=data[self.edge].mean(1)
                if i==attrs["NORMAL"]:
                    extra=normalize(extra)
            updated[i]=np.vstack([data,extra.astype(data.dtype)])
        xyz=updated[attrs["POSITION"]]
        tri=stitch(self.base,self.streams,xyz)
        updated[p["indices"]]=tri.astype("<u4").reshape(-1,1)
        # Re-evaluate normals for the new rings in each animated pose,
        # blending only the geometric change into existing bent normals.
        ids=np.arange(self.count,len(xyz))
        local=tri[len(self.base):]
        old_norm=updated[attrs["NORMAL"]]
        newbase=None
        for target in [None,*p["targets"]]:
            q=xyz if target is None else xyz+updated[target["POSITION"]]
            n=normals(q.astype(float),local)[ids]
            inherited=old_norm[ids] if target is None else old_norm[ids]+updated[target["NORMAL"]][ids]
            # Protect the recessed lining's escape direction.
            a=.33*smooth(3.4,1.,self.new_level)[:,None]
            normal=normalize(inherited*(1.-a)+n*a)
            if target is None:
                newbase=normal
            else:
                updated[target["NORMAL"]][ids]=normal-newbase
        old_norm[ids]=newbase
        return repack(doc,raw,updated)

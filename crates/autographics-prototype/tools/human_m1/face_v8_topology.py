"""Conforming face refinement on the skinned, UV-split AGE head."""
import numpy as np

from surface import smooth,normalize,normals
from verify import require


def rings(p,f,mark):
    """One shared midpoint per selected render edge, including transition faces.

    mark is evaluated on positions, so both banks of a UV seam split equally.
    Keep every source triangle's winding for zero, one, two or three cuts.
    """
    edges=np.stack([f,np.roll(f,-1,axis=1)],2).reshape(-1,2)
    unique,back=np.unique(np.sort(edges,axis=1),axis=0,return_inverse=True)
    cut=mark(unique)
    edge=unique[cut]
    mids=np.full(len(unique),-1,dtype=np.int64)
    mids[cut]=len(p)+np.arange(len(edge))
    ids=mids[back.ravel()].reshape(-1,3)
    hit=ids>=0
    count=hit.sum(1)
    children=[f[count==0]]
    for size in (1,2):
        for i in range(3):
            take=(count==size)&(hit[:,i] if size==1 else ~hit[:,i])
            a,b,c=np.roll(f[take],-i,axis=1).T
            d,e,g=np.roll(ids[take],-i,axis=1).T
            if size==1:
                children.extend([np.c_[a,d,c],np.c_[d,b,c]])
            else:
                children.append(np.c_[g,e,c])
                # Minimise the remaining diagonal across the two-cut quad.
                choose=np.linalg.norm(2*p[a]-p[b]-p[c],axis=1)<=np.linalg.norm(2*p[b]-p[a]-p[c],axis=1)
                children.extend([np.c_[a,b,e][choose],np.c_[a,e,g][choose],
                                 np.c_[a,b,g][~choose],np.c_[b,e,g][~choose]])
    a,b,c=f[count==3].T
    d,e,g=ids[count==3].T
    children.extend([np.c_[a,d,g],np.c_[b,e,d],np.c_[c,g,e],np.c_[d,e,g]])
    out=np.concatenate(children)
    require(len(out)==len(f)+int(count.sum()) and np.min(out)>=0,"Incomplete refinement")
    return edge,out,np.bincount(count,minlength=4).tolist()


def geometric(p,f,weld,unique):
    return normals(p[unique],weld[f])[weld]


class Grid:
    def __init__(self,m):
        self.model=m
        p=m.p
        def mark(edges):
            a,b=edges.T
            q=.5*(p[a]+p[b])
            x,y,z=q.T
            x=abs(x)
            # Skip already sub-millimetre nasal support loops and internal mouth.
            lid=(abs(x-31.)<22.)&(abs(y-30.)<19.)&(z>-31.)
            lip=(x<30.)&(abs(y-m.seam)<14.)&(z>-10.)
            frontal=(x<80.)&(y>-76.)&(y<151.)&(z>-83.)
            length=np.linalg.norm(p[a]-p[b],axis=1)
            pitch=np.where(lid,.74,np.where(lip,.86,1.95))
            both=m.head[a]&m.head[b]
            return both & frontal & (length>pitch)
        self.edges,self.faces,self.counts=rings(p,m.f,mark)
        a,b=self.edges.T
        mid=.5*(p[a]+p[b])
        x,y,z=mid.T
        # Bound the projected edges in regions of near contact. Keep original
        # pore, rim, eye and lip addresses stable while rounding coarse cheeks.
        free=smooth(-75.,-34.,z)*smooth(-75.,-63.,y)*smooth(148.,124.,y)
        nose=smooth(26.,19.,abs(x))*smooth(-25.,-17.,y)*smooth(27.,17.,y)
        oral=smooth(32.,24.,abs(x))*smooth(18.,11.,abs(y-m.seam))
        eye=smooth(24.,16.,abs(abs(x)-30.))*smooth(19.,11.,abs(y-29.))
        self.free=free*(1.-np.maximum.reduce([nose,oral,eye]))
        self.stats=dict(edges=len(a),by_cuts=self.counts,source_faces=len(m.f),surface_faces=len(self.faces),
                        forehead=int((y>54).sum()),eye=int((eye>.2).sum()),oral=int((oral>.2).sum()),
                        cheek=int(((abs(x)>26)&(y<16)&(y>-46)).sum()))
        require(min(self.stats[n] for n in ("forehead","eye","oral","cheek"))>30,"Insufficient regional coverage")

    def extend(self,data):
        a,b=self.edges.T
        return np.concatenate([data,.5*(data[a]+data[b])])

    def shape(self,p):
        m=self.model
        a,b=self.edges.T
        n=geometric(p,m.f,m.weld,m.unique)
        delta=p[b]-p[a]
        mid=.5*(p[a]+p[b])
        # Cubic Hermite midpoint correction estimated from signed normal turn.
        height=.125*((n[b]-n[a])*delta).sum(1)
        cap=np.minimum(.16,.08*np.linalg.norm(delta,axis=1))
        weight=self.free*smooth(.45,.93,(n[a]*n[b]).sum(1))
        height=weight*np.clip(height,-cap,cap)
        mid+=height[:,None]*normalize(n[a]+n[b])
        return np.vstack([p,mid])


def edge_audit(f):
    pairs=np.concatenate([f[:,[0,1]],f[:,[1,2]],f[:,[2,0]]])
    signs=np.where(pairs[:,0]<pairs[:,1],1,-1)
    a,b=np.sort(pairs,axis=1).astype(np.int64).T
    require((a!=b).all(),"Weld collapsed a triangle")
    _,idx,num=np.unique(a*(int(b.max())+1)+b,return_inverse=True,return_counts=True)
    return dict(boundary=int((num==1).sum()),nonmanifold=int((num>2).sum()),
                inconsistent=int(((num==2)&(np.bincount(idx.ravel(),weights=signs)!=0)).sum()),
                euler=int(np.unique(f).size-len(num)+len(f)))

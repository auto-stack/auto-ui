"""Conforming contour cuts on registered AGE V8 eyelids and vermilion."""
import numpy as np
from scipy.sparse import coo_matrix
from scipy.sparse.csgraph import connected_components

from face_v8_eyes import UPPER,LOWER
from face_v8_topology import rings
from nose_v5_mesh import stitch
from verify import require


def circuit(p,f,level,skin,xcenter):
    """Extract the outermost closed contour. Reject seam crossings and branches."""
    h=level[f]
    use=(h.min(1)<0)&(h.max(1)>=0)&skin[f].all(1)
    hit=np.where(use)[0]
    t=h[use]<0
    odd=(t!=np.roll(t,1,axis=1))&(t!=np.roll(t,-1,axis=1))
    i,j,k=np.take_along_axis(f[hit],(odd.argmax(1)[:,None]+np.arange(3))%3,1).T
    endpoints=np.vstack([np.c_[i,j],np.c_[i,k]])
    e,inv,counts=np.unique(np.sort(endpoints,axis=1),axis=0,return_inverse=True,return_counts=True)
    r,s=inv.ravel().reshape(2,-1)
    g=coo_matrix((np.ones(len(r)),(r,s)),shape=(len(e),)*2)
    n,labels=connected_components(g,directed=False)
    candidates=[]
    for label in range(n):
        ids=np.where(labels==label)[0]
        if len(ids)<100 or not np.all(counts[ids]==2):
            continue
        points=p[e[ids]].mean(1)
        if abs(points[:,0].mean()-xcenter)<5.:
            candidates.append((points[:,2].mean(),label))
    require(candidates,'No complete outer ring')
    label=max(candidates)[1]
    active=labels[r]==label
    ids=np.where(labels==label)[0]
    edge=e[ids]
    a,b=level[edge].T
    # Small triangle slivers are worse for expression stability than a small
    # movement along an edge. One shared interpolation parameter for all poses.
    u=np.clip(a/(a-b),.22,.78)
    cut=(i[active],j[active],k[active],np.searchsorted(ids,r[active]),np.searchsorted(ids,s[active]))
    require(len(edge)==len(cut[0]),'Invalid circuit')
    return hit[active],edge,u,cut


def contours(p,f,skin,balls,sockets):
    """Two rings per opening in neutral space plus an anterior iris refinement."""
    x,y,z=p.T
    seam=p[520,1]
    size=len(p)
    edge,weight,split=[],[],[]
    touched=np.zeros(len(f),bool)
    stats={}
    def append(name,level,xc):
        nonlocal size
        active,e,u,(i,j,k,r,s)=circuit(p,f,level,skin,xc)
        require(not touched[active].any(),'Overlapping facial rings')
        touched[active]=True
        split.append((i,j,k,r+size,s+size))
        edge.append(e)
        weight.append(u)
        stats[name]=len(e)
        size+=len(e)
    for side in (-1,1):
        c,_=sockets[side]
        # Oblique canthal axis through the actual lid guides.
        corner=p[[UPPER[side][0],LOWER[side][0],UPPER[side][-1],LOWER[side][-1]]]
        xc=corner[:,0].mean()
        line=(corner[2:].mean(0)-corner[:2].mean(0))
        tilt=np.clip(line[1]/line[0],-.10,.10)
        v=y-c[1]-tilt*(x-xc)
        for n,offset in enumerate((0.,2.55)):
            level=np.hypot((x-xc)/(14.1+offset),v/(6.45+offset))-1.
            append(('lid_' if n==0 else 'fold_')+str(side),np.maximum(level,(-z-28.)*.4),xc)
    for n,offset in enumerate((0.,3.1)):
        bow=1.12*np.exp(-((abs(x)-5.3)/3.7)**2)-.51*np.exp(-(x/3.2)**2)
        v=y-seam
        level=np.hypot(x/(26.7+offset),v/(8.65+offset+.72*bow*(v>0)))-1.
        append('vermilion' if n==0 else 'orbicularis',np.maximum(level,(-z-15.)*.4),0.)
    e=np.concatenate(edge)
    u=np.concatenate(weight)[:,None]
    q=np.vstack([p,p[e[:,0]]*(1.-u)+p[e[:,1]]*u])
    new=stitch(f[~touched],tuple(np.concatenate(x) for x in zip(*split)),q)
    # Subdivide the central ocular chart. Old polar edge spacing left few
    # samples on the pupillary margin, even at the source mesh resolution.
    front=np.zeros(len(q),bool)
    for side,ids in balls.items():
        c,r=sockets[side]
        a=(p[ids,2]-c[2])/r
        front[ids]=(a>np.cos(.441))&(a<.99999)
    extra,new=rings(q,new,lambda edges: front[edges].all(1))[:2]
    require(len(extra)>1200 and extra.max()<len(p),'Unregistered iris edge')
    stats['ocular_rows']=len(extra)
    e=np.vstack([e,extra])
    u=np.vstack([u,np.full((len(extra),1),.5)])
    require(len(new)==len(f)+2*len(e),'Unpaired face split')
    return e,u,new,stats

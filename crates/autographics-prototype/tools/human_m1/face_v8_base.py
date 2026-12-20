"""Read the five registered V7 meshes, including incisor and tongue inserts."""
from pathlib import Path
import numpy as np
from scipy.sparse import coo_matrix
from scipy.sparse.csgraph import connected_components

from face_v6_model import surface_component
from nose_report import rowmap
from nose_views import CENTRES
from nose_v5_mesh import parse,channel
from verify import require


class Head:
    def __init__(self,path,actor):
        self.actor=actor
        self.blob=Path(path).read_bytes()
        self.doc,self.buffer=parse(self.blob)
        self.prim=self.doc["meshes"][0]["primitives"][0]
        self.attr=self.prim["attributes"]
        require(self.doc["nodes"][0]["name"]==actor and len(self.prim["targets"])==3,"Expected a V7 head")
        self.origin=np.array(CENTRES[actor])*1000.
        self.p=self.read(self.attr["POSITION"])*1000.-self.origin
        self.f=self.read(self.prim["indices"]).astype(int).reshape(-1,3)
        self.moves=[self.read(t["POSITION"])*1000. for t in self.prim["targets"]]
        self.ids=rowmap()
        p=self.p
        self.head,self.unique,self.weld=surface_component(p,self.f,self.ids[520])
        a,b=self.f.ravel(),np.roll(self.f,1,axis=1).ravel()
        graph=coo_matrix((np.ones(len(a),np.uint8),(a,b)),shape=(len(p),)*2)
        _,cc=connected_components(graph,directed=False)
        count=np.bincount(cc)
        centers=np.stack([np.bincount(cc,weights=v)/count for v in p.T],axis=1)
        oral=(count==392)&(abs(centers[:,0])<26.)&(centers[:,1]<-20.)&(centers[:,1]>-55.)&(centers[:,2]>-40.)
        travel=np.bincount(cc,weights=self.moves[0][:,1])/count
        self.teeth=(oral&(abs(travel)<.5))[cc]
        self.tongue=(oral&(travel<-2.))[cc]
        self.component=cc
        require(self.teeth.sum()==2352 and self.tongue.sum()==392,"Unexpected oral inserts")
        self.x,self.y,self.z=p.T
        self.a=abs(self.x)
        self.sign=np.sign(self.x)
        self.seam=float(p[self.ids[520],1])
        self.width=float(p[self.ids[7195],0])
        self.sn=float(p[self.ids[5072],1])
        self.root=p[self.ids[7119]].copy()
        self.facial_uv=self.read(self.attr["TEXCOORD_0"])
        self.rest_colors=self.read(self.attr["COLOR_0"])

    def read(self,index):
        return channel(self.doc,self.buffer,index).astype(float)

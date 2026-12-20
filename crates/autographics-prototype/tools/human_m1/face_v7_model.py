"""Compose V7 scan transfer, contact, eye and optical layers in one GLB."""
from pathlib import Path

import numpy as np

from face_v6_model import Midface,rotate
from face_v7_eyes import eyes
from face_v7_oral import tongue,mouth,mouth_color
from face_v7_surface import transfer
from face_v7_skin import build,apply
from mv_measure import read_json
from nose_v5_mesh import channel,repack,parse
from surface import normals
from verify import require

PRIOR=Path(__file__).with_name("face_v7.at")
BOUNDS=dict(drop=(-.5,1.9),lip=(-1.8,1.2),channel=(-1.8,1.2),smile=(0.,1.25),clearance=(0.,3.),
            dense=(.1,1.),measured=(.1,1.),skin=(.4,1.))


def check(c):
    limits={**BOUNDS,"lash":(0.,1.),"bow":(.12,1.)}
    require(set(BOUNDS)<=set(c)<=set(limits),"Unexpected V7 controls")
    for name in c:
        lo,hi=limits[name]
        require(type(c[name]) in (float,int) and lo<=c[name]<=hi,"Invalid "+name)


def defaults(key):
    data=read_json(PRIOR)
    return {**data["defaults"],**data["controls"][key]}


class Head:
    def __init__(self,path,actor,lab,cooked=None):
        from face_v6_model import population_controls
        gain=population_controls(read_json(lab/"population.json")) if cooked is None else cooked[0]
        m=self.m=Midface(path,actor,gain)
        self.actor=actor
        self.T=tongue(m)
        self.eye,self.lid,color,eye_stats=eyes(m)
        self.color=mouth_color(m,color,self.T)
        self.base,self.smile,self.relief,metrics=transfer(m,lab) if cooked is None else cooked[1:]
        require(all(a.shape==m.p.shape and np.isfinite(a).all() and not a[~m.head].any()
                    for a in (self.base,self.smile,self.relief)),"Incorrect recipient layers")
        self.proof=dict(transfer=metrics,eye=eye_stats)
        self.layers={}
        self.affected=m.head|(self.eye!=0).any(1)|(self.lid!=0).any(1)
        self.faces=m.weld[m.f[self.affected[m.f].any(1)]]
        self.orig=[self.geom(m.p+d) for d in [0,*m.moves[:2]]]

    def geom(self,p):
        return normals(p[self.m.unique],self.faces)[self.m.weld]

    def pose(self,c):
        check(c)
        m=self.m
        delta,jaw,smile=mouth(m,self.T,c)
        position=m.p+delta+self.eye+self.base*c["dense"]+self.relief*c["measured"]
        return position,m.moves[0]+jaw,m.moves[1]+smile+self.lid+self.smile*c["dense"]

    def bake(self,c):
        m=self.m
        p,j,s=self.pose(c)
        doc,raw=parse(m.blob)
        streams={}
        def update(index,value,mask):
            old=channel(doc,raw,index).copy()
            old[mask]=value[mask]
            require(np.isfinite(old).all(),"Nonfinite V7 vertex")
            streams[index]=old
        old_n=m.read(m.attr["NORMAL"])
        changed=np.any((p!=m.p)|(j!=m.moves[0])|(s!=m.moves[1]),axis=1)
        require(not changed[(m.moves[2]!=0).any(1)].any(),"Globe moved")
        # Recompute the one-ring normals, sharing position across UV cuts.
        shade=self.affected&np.isin(m.weld,np.unique(m.weld[m.f[changed[m.f].any(1)]]))
        n=rotate(self.orig[0],self.geom(p),old_n)
        update(m.attr["POSITION"],(p+m.origin)*.001,changed)
        update(m.attr["NORMAL"],n,shade)
        tone=self.color.copy()
        if c.get("lash",1.)!=1.:
            # Tint at the eyelid rim modulates the existing occlusion.
            # Do not darken the whole upper orbital shadow twice.
            lid=m.head&(m.y>10.)&(m.a>7.)
            tone[lid]=m.rest_colors[lid]+c["lash"]*(self.color[lid]-m.rest_colors[lid])
        update(m.attr["COLOR_0"],tone,(tone!=m.rest_colors).any(1))
        for index,d in enumerate((j,s)):
            target=m.prim["targets"][index]
            update(target["POSITION"],d*.001,changed)
            posed=rotate(self.orig[index+1],self.geom(p+d),old_n+m.read(target["NORMAL"]))
            update(target["NORMAL"],posed-n,shade)
        if c["skin"] not in self.layers:
            self.layers[c["skin"]]=build(m,c["skin"])
        layers=self.layers[c["skin"]]
        raw=apply(doc,raw,layers)
        doc["asset"]["copyright"]+=" AGE Human V7, procedural eye and oral poses. Fine relief adapted from Human Face by thunk3d.scanner, CC BY 4.0. See CREDITS.md."
        return repack(doc,raw,streams),dict(**self.proof,skin=layers[-1])

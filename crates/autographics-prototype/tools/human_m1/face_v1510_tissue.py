"""V15.10 adult facial controls operating on a posed bare rig in millimetres."""
import numpy as np
from scipy.spatial import cKDTree
from scipy.spatial.transform import Rotation

from face_v6_model import surface_component
from face_v6_stats import rigid
from face_v8_eyes import UPPER,LOWER
from face_v11_eye import socket
from face_v12_eye import CHART
from face_v156_lid import masks,closure
from face_v158_oral import dental_parts
from face_v159 import load as baseline
from nose_v5_mesh import parse,channel
from surface import smooth
from verify import require

SIDES=(-1,1)


def polar(axis):
    x,y,z=axis
    return np.degrees([np.arctan2(x,z),np.arctan2(y,np.hypot(x,z))])


def orient(yaw,pitch):
    return Rotation.from_euler('YX',[yaw,-pitch],degrees=True).as_matrix().T


def pair(values):
    x=np.asarray(values,float)
    require(x.shape in ((),(2,)) and np.isfinite(x).all(),'Expected scalar or two sides')
    return np.broadcast_to(x,(2,))


def gaze(values):
    x=np.asarray(values,float)
    require(x.shape in ((2,),(2,2)) and np.isfinite(x).all(),'Expected yaw/pitch or two rays')
    return np.broadcast_to(x,(2,2))


class Eye:
    def __init__(self,p,blink,side,uv,skin,shell,detail,seal):
        self.side=side
        half=p[:,0]*side>0.
        self.ids=np.flatnonzero(half&shell)
        ball=p[self.ids]
        self.c,self.r=socket(ball)
        self.local=ball-self.c
        pole=(self.local[:,2]>0.)&(np.linalg.norm(uv[self.ids]-CHART,axis=1)<2.e-5)
        require(pole.sum()==64,'Missing corneal axis')
        self.axis=self.local[pole].mean(0)
        self.base=orient(*polar(self.axis))
        self.guide=np.array(UPPER[side]+LOWER[side])
        self.split=len(UPPER[side])
        x,y,z=(p-self.c).T
        w=smooth(25.,15.,abs(x))*smooth(21.,9.,abs(y))*smooth(-6.,7.,z)
        w*=skin
        w[half&detail]=1.
        self.patch=np.flatnonzero(w>0.)
        self.envelope=w[self.patch,None]
        self.open=p[self.patch]-self.c
        self.closed=self.open+blink[self.patch]
        # The M1 temporal wall can transmit oblique rays at a different
        # socket position. Tilt the outer channel without closing the gap
        # through the opposite lid or shrinking the globe.
        self.closed[:,1]+=closure(self.closed*[side,1.,1.],seal)
        self.neutral=self.gap(p[self.guide],self.c)
        self.shut=self.gap((p+blink)[self.guide],self.c)
        self.crease=smooth(16.,8.,abs(x[self.patch]))*smooth(11.,5.,abs(y[self.patch]))*smooth(4.,10.,z[self.patch])
        self.lift=self.crease*(smooth(-2.,2.,y[self.patch])-.24)

    def gap(self,points,centre):
        local=(points-centre)*[self.side,1.,1.]
        upper,lower=np.split(local,[self.split])
        return float(np.interp(0.,upper[:,0],upper[:,1])-np.interp(0.,lower[:,0],lower[:,1]))

    def pose(self,q):
        rot,centre=rigid(self.local,q[self.ids])
        return centre,polar(self.axis@rot),self.gap(q[self.guide],centre)

    def drive(self,q,lid,angles):
        c,src,original=self.pose(q)
        if angles is not None:
            ray=np.clip(angles,[-16.,-14.],[16.,14.])
            q[self.ids]=self.local@self.base.T@orient(*ray)+c
        else:
            ray=src
        if lid is None and angles is None:
            return
        lid=original if lid is None else np.clip(lid,self.shut,self.neutral+2.4)
        if lid<.10:
            lid=self.shut
        rest=self.neutral
        ids=self.patch
        # Interpolate toward a calibrated seal in the current socket frame.
        # Keep both lash ribbons in the same chart as their attachment points.
        if lid<original:
            t=(original-lid)/max(original-self.shut,1.e-6)
            q[ids]+=(t*self.envelope)*(self.closed+c-q[ids])
        elif original<rest:
            t=min(1.,(lid-original)/max(rest-original,1.e-6))
            q[ids]+=(t*self.envelope)*(self.open+c-q[ids])
        # Keep the rim close to the moving sphere during lid tracking.
        residual=lid-self.gap(q[self.guide],c)
        track=.059*(ray[1]-src[1])*smooth(.35,3.5,lid)
        if lid>self.shut+.1 and abs(track)+abs(residual)>.001:
            a=q[ids]-c
            y,z=a[:,1],a[:,2]
            dy=self.lift*residual+self.crease*track
            dz=np.sqrt(np.maximum(.01,z*z-dy*(2.*y+dy)))-z
            q[ids,1]+=dy
            q[ids,2]+=smooth(5.,10.,z)*dz


class Driver:
    """The input coordinate frame is the V15.9 transfer geometry, +Y up, +Z forward."""
    def __init__(self,k,p,f,moves):
        require(k in ('f1','m1') and moves.shape==(13,*p.shape),'Unexpected rig')
        doc,buf=parse(baseline(k,'bare'))
        uv=channel(doc,buf,doc['meshes'][0]['primitives'][0]['attributes']['TEXCOORD_0'])
        require(len(p)==len(uv),'Expected bare topology')
        skin=surface_component(p,f,520)[0]
        shell,detail=masks(uv)
        dental,parts=dental_parts(p,f,uv)
        self.upper,self.lower=[np.concatenate(group) for group in (parts[:6],parts[6:])]
        self.teeth=np.flatnonzero(dental)
        self.eyes=[Eye(p,moves[3],s,uv,skin,shell,detail,.12 if k=='m1' else 0.) for s in SIDES]
        self.k,self.p,self.f,self.m=k,p,f,moves
        self.uv,self.parts=uv.copy(),parts
        x,y,z=p.T
        u=y-p[520,1]
        self.region=np.flatnonzero(skin&(abs(x)<35.)&(abs(u)<28.)&(z>p[520,2]-35.))
        w=smooth(60.,25.,abs(x))*smooth(35.,9.,abs(u))*smooth(-62.,-31.,z)*skin
        self.mouth=np.flatnonzero(w>0.)
        self.envelope=w[self.mouth]
        self.closed=p+moves[8]
        self.seam=self.closed[468,1]-self.closed[493,1]
        # A unit increase in vertical opening apportions jaw travel and upper
        # lip lift. Suppress remote facial effects of the native jaw target.
        action=.85*moves[0]+.17*moves[11]+.24*moves[12]
        action/=action[468,1]-action[493,1]
        self.jaw=action[self.mouth]*self.envelope[:,None]
        self.lower_rate=action[self.lower].mean(0)

    def measure(self,q):
        eyes=[e.pose(q) for e in self.eyes]
        return dict(lip_mm=float(q[468,1]-q[493,1]),width_mm=float(q[7803,0]-q[435,0]),
                    lid_mm=[v[2] for v in eyes],gaze_deg=[v[1].tolist() for v in eyes])

    def oral(self,q,lip,width,teeth):
        start=q[468,1]-q[493,1]
        change=0. if lip is None else np.clip(lip,self.seam,14.)-start
        width0=q[7803,0]-q[435,0]
        ids=self.mouth
        if change>0.:
            q[ids]+=change*self.jaw
        elif change<0.:
            # Use the sealed bilabial pose rather than compressing the
            # standing lip mesh into a thin strip.
            t=-change/max(1.e-6,start-self.seam)
            anchor=(q[[468,493]]-self.closed[[468,493]]).mean(0)
            q[ids]+=t*self.envelope[:,None]*(self.closed[ids]+anchor-q[ids])
            q[self.teeth]+=t*(self.closed[self.teeth]+anchor-q[self.teeth])
        span=q[7803,0]-q[435,0]
        request=width0 if width is None else np.clip(width,width0-8.,width0+12.)
        mid=.5*(q[7803,0]+q[435,0])
        q[ids,0]+=(request/span-1.)*self.envelope*(q[ids,0]-mid)
        # Common dental motion preserves arch separation. Additional lower
        # travel is carried by the mandible, without scaling the enamel.
        teeth=np.clip(teeth,-2.,3.)
        q[self.teeth,1]-=teeth
        q[self.lower]+=max(change,0.)*self.lower_rate
        tree=cKDTree(q[self.region])
        offset=0.
        for attempt in range(6):
            gap=tree.query(q[self.teeth],distance_upper_bound=1.25)[0].min()
            if gap>.95 or attempt==5:
                break
            step=min(1.20,max(.22,(1.06-gap)*1.28))
            q[self.teeth,2]-=step
            offset+=step
        return dict(teeth_mm=float(teeth),setback_mm=float(offset),clearance_bound_mm=float(min(gap,1.25)))

    def drive(self,q,lip_mm=None,lid_mm=None,gaze_deg=None,width_mm=None,teeth_mm=0.):
        require(q.shape==self.p.shape and np.isfinite(q).all() and
                all(x is None or np.isfinite(float(x)) for x in (lip_mm,width_mm,teeth_mm)),'Bad pose')
        lids=[None]*2 if lid_mm is None else pair(lid_mm)
        rays=[None]*2 if gaze_deg is None else gaze(gaze_deg)
        dst=np.array(q,float,copy=True)
        stats={}
        if lip_mm is not None or width_mm is not None or teeth_mm:
            stats=self.oral(dst,lip_mm,width_mm,teeth_mm or 0.)
        for eye,lid,ray in zip(self.eyes,lids,rays):
            eye.drive(dst,lid,ray)
        return dst,dict(**self.measure(dst),**stats)

    def audit(self,positions,times=None,quick=False):
        from face_v1510_tissue_track import audit
        return audit(self,positions,times,quick)

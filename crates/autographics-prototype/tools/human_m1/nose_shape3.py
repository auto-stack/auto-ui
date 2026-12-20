"""V3 local shape space and view-dependent geometric occlusion diagnostics."""
from pathlib import Path
import numpy as np
from scipy.optimize import lsq_linear

from nose_basis import Chart, DONOR_CREDIT
from nose_soft import _attribute
from nose_skin import apply
from nose_views import MACRO
from surface import smooth
from verify import require

RANGES=dict(ala=(-1.6,1.75),graft=(-.7,1.6),edge=(-.9,1.5),sulcus=(-1.,1.1),
            arch=(-1.6,2.25),slope=(-1.25,1.65),sill=(-1.,1.2),spread=(-1.7,1.7),
            size=(-.23,.28),aspect=(-.20,.22),twist=(-1.35,1.35),vault=(-1.6,1.6),
            tip=(-3.,3.),drop=(-2.8,2.8),roundness=(-1.75,1.75),crest=(-3.65,3.65),
            column=(-1.6,1.6),philtrum=(-1.2,1.2),bridge=(-2.,2.),mean=(0.,.85))


def paths(p,f,weights,az,el,step=.1):
    """Depth-test the original cavity label on the deformed local surface.

    A high-resolution ray grid for a fixed 457 mm camera. No RGB threshold,
    illumination, texture or new material enters this measurement.
    """
    require(type(step) in (int,float) and np.isfinite(step) and step>0.,"Invalid ray spacing")
    az,el=np.deg2rad([az,el])
    direction=np.array([np.sin(az)*np.cos(el),np.sin(el),np.cos(az)*np.cos(el)])
    right=np.array([np.cos(az),0.,-np.sin(az)])
    up=np.cross(direction,right)
    inv=457./(457.-p@direction)
    xy=p@np.stack([right,up]).T*inv[:,None]/step
    uv=xy[f]
    lo=np.ceil(uv.min(1)).astype(int)
    wh=np.floor(uv.max(1)).astype(int)-lo+1
    length=wh[:,0]*wh[:,1]
    require(length.sum()<8000000,"Unbounded ray extent")
    ids=np.repeat(np.arange(len(f)),length)
    at=np.arange(len(ids))-(np.cumsum(length)-length)[ids]
    q=lo[ids]+np.c_[at%wh[ids,0],at//wh[ids,0]]
    a,b,c=uv.transpose(1,0,2)
    def cross(x,y):
        return x[:,0]*y[:,1]-x[:,1]*y[:,0]
    area=cross(b-a,c-a)
    ok=abs(area[ids])>1.e-8
    den=np.where(ok,area[ids],1.)
    r=q-a[ids]
    x,y=cross(r,(c-a)[ids])/den,cross((b-a)[ids],r)/den
    ok&=(x>=0)&(y>=0)&(x+y<=1.)
    if not ok.any():
        return dict(visible_mm2=0.,visible_samples=0,total_samples=0,step_mm=step)
    pix,tri=np.unique(q[ok],axis=0,return_inverse=True)
    tri=tri.ravel()
    vertices=f[ids[ok]]
    w=np.c_[1-x-y,x,y][ok]*inv[vertices]
    distance=w.sum(1)
    order=np.lexsort((-distance,tri))
    near=order[np.r_[True,np.diff(tri[order])!=0]]
    label=(w*weights[vertices]).sum(1)/distance
    inside=label[near]>.5
    all_hits=len(np.unique(tri[label>.5]))
    return dict(visible_mm2=float(inside.sum()*step**2),visible_samples=int(inside.sum()),
                total_samples=all_hits,step_mm=step)


class Nasal(Chart):
    def __init__(self,root,key,population=True):
        super().__init__(root,key)
        self.lining=smooth(.235,.135,_attribute(self.doc,self.bin,
                    self.prim["attributes"]["COLOR_0"])[self.rows[self.unique],0].astype(float))
        # Restrict the legacy cavity label to the two wall-connected
        # components. Other dark vertex colours include the upper lip.
        from scipy.sparse.csgraph import connected_components
        active=self.lining>.01
        _,groups=connected_components(self.average[active,:][:,active],directed=False)
        seed=self.indices["wall"].ravel()
        require(active[seed].all(),"Missing cavity labels")
        keep=np.unique(groups[np.searchsorted(np.flatnonzero(active),seed)])
        require(len(keep)==2,"Expected two separate linings")
        self.lining[active]*=np.isin(groups,keep)
        self.axes=self.columns()
        if population:
            basis=self.load_population()
            self.axes["mean"]=basis[0]
            self.axes.update({f"pc{i+1}":v for i,v in enumerate(basis[1:])})
        self.bounds={k:RANGES.get(k,(-2.,2.)) for k in self.axes}

    def columns(self):
        x,y,z=self.p.T
        a,sgn=abs(x),np.sign(x)
        dx=a-self.rim[0]
        dy=y-self.rim[1]
        dz=z-self.rim[2]
        k=self.scale
        def g(cx,cy,cz,w,h,d):
            return np.exp(-((a-k*cx)/w)**2-((y-cy)/h)**2-((z-cz*k)/d)**2)
        def vec(dx=0.,dy=0.,dz=0.):
            return np.stack(np.broadcast_arrays(sgn*dx,dy,dz),1)
        wing=g(15.55,-5.7,-12.,4.65,5.7,5.7)
        lower=g(15.8,-8.75,-14.8,4.3,3.5,4.5)
        back=g(16.5,-10.8,-17.7,4.5,1.85,4.75)
        groove=g(19.,-5.,-17.,2.4,6.,5.)
        rim=g(12.15,-5.8,-10.,3.9,3.7,4.1)
        front=g(8.3,-4.9,-7.9,3.8,3.3,3.8)
        inner=g(5.3,-6.2,-10.,3.2,3.,4.2)
        roll=g(14.,-6.6,-11.7,4.,4.8,4.5)
        crest=g(0.,11.,-4.,5.4,8.3,6.8)
        tip=g(0.,-.9,-1.,7.8,7.35,7.2)
        pad=g(4.,-1.1,-3.,5.75,5.,6.75)
        col=g(0.,-6.3,-6.8,3.45,3.8,6.4)
        # A local cross-section separates the external lip from the mantle.
        # Constrain the direction at corresponding anatomical ring landmarks.
        outer,lip=self.indices["outer"],self.indices["lip"]
        along=np.zeros(len(x))
        lateral=[7,8,9,10]
        o,l=outer[:,lateral],lip[:,lateral]
        along[o]=1.
        along[l]=-1.
        boundary=abs(along)>0.
        for _ in range(23):
            along=np.where(boundary,along,self.average@along)
        thick=vec(.22*along,-.13*along,.08*along)
        band=smooth(2.,4.,a)*smooth(9.5,5.2,np.hypot(dx,dz))*smooth(6.,2.,abs(dy-.34*dz))
        raw=dict(ala=vec(.86*wing+.32*lower,-.16*lower,.25*wing),
                 graft=vec(.11*lower,-.60*lower,.88*lower+.58*wing-.35*back),
                 edge=thick+vec(.14*roll,-.10*lower,.22*wing),
                 sulcus=vec(-.21*groove,.23*back,-.91*groove-.58*back),
                 arch=vec(-.08*rim,1.05*rim-.32*front,-.25*rim),
                 slope=vec(0.,.86*roll-.61*inner,.09*rim),
                 sill=vec(0.,-.84*g(9.,-8.5,-16.4,5.6,3.6,4.7),.22*lower),
                 spread=vec(band),size=vec(dx*band,.58*dy*band,dz*band),
                 aspect=vec(dx*band,-.6*dy*band,-.91*dz*band),
                 twist=vec(-.22*dz*band,-.12*dx*band,-.22*dx*band),
                 vault=vec(0.,front-.38*roll-.35*inner,.05*front),
                 tip=vec(0.,0.,tip),drop=vec(0.,-tip-.16*col,.13*tip),
                 roundness=vec(.47*pad,-.22*pad,.91*pad-.60*tip),
                 crest=vec(0.,0.,crest),
                 column=vec(.15*col,-.40*col,.74*col),
                 philtrum=vec(0.,0.,g(0.,-11.,-15.,4.3,3.25,5.5)),
                 bridge=vec(0.,0.,g(0.,5.3,-1.,6.8,4.5,5.8)))
        return {name:self.diffuse(field,3 if name=="edge" else 7)*self.locked[:,None]
                for name,field in raw.items()}

    def clamp(self,c):
        return {k:round(float(np.clip(v,*self.bounds[k])),7) for k,v in c.items()}

    def parameters(self,**kwargs):
        require(set(kwargs)<=set(self.axes),"Unknown controls")
        return {k:kwargs.get(k,0.) for k in self.axes}

    def displacement(self,c):
        require(c.keys()==self.axes.keys(),"Incompatible nasal basis")
        for k,v in c.items():
            lower,upper=self.bounds[k]
            require(type(v) in (float,int) and lower<=v<=upper,"Bad control "+k)
        delta=sum(self.axes[k]*c[k] for k in c)
        require(np.max(np.linalg.norm(delta,axis=1))<=4.6,"Excessive V3 displacement")
        return delta

    def make(self,c,skin=.84):
        return apply(self.write_delta(self.displacement(c),DONOR_CREDIT),self.key,skin)

    def project(self,delta,population=True):
        # Fit only coordinates on the original chart. Fine-only vertices
        # and all camera pixels are excluded from this optimization.
        keep=[k for k in self.axes if population or k in RANGES and k!="mean"]
        use=self.mask & (np.arange(len(delta))%5!=0)
        weight=np.sqrt(self.areas[use])[:,None]
        A=np.stack([(self.axes[k][use]*weight).ravel() for k in keep],1)
        y=(delta[use]*weight).ravel()
        reg=np.diag([.12 if k.startswith("pc") else .21 for k in keep])
        z=lsq_linear(np.vstack([A,reg]),np.r_[y,np.zeros(len(keep))],
                     bounds=np.array([self.bounds[k] for k in keep]).T)
        require(z.success,"Basis projection failed")
        return self.clamp(self.parameters(**dict(zip(keep,z.x))))

    def geometry(self,delta,views=("front","left","profile","right","low","base")):
        q=self.p+delta
        ix=self.indices
        sel=[7,8,9,10]
        lengths=np.linalg.norm(q[ix["outer"]]-q[ix["lip"]],axis=2)[:,sel]
        return dict(edge_mean_mm=float(lengths.mean()),edge_min_mm=float(lengths.min()),
                    projected={v:paths(q+self.tip,self.tri,self.lining,a,e) for v,a,e in MACRO if v in views})

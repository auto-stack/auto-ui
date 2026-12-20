"""Soft-tissue chart and visibility-aware nasal deformation on baked AGE M1 meshes.

Positions use millimetres and local coordinates facing +Z. All offsets are
defined in the welded neutral pose and transported with existing morphs.
"""
import json
import struct
from numbers import Real

import numpy as np
from scipy.interpolate import PchipInterpolator
from scipy.sparse import eye,diags
from scipy.sparse.linalg import spsolve
from scipy.spatial import cKDTree

from nose_contours import describe
from nose_fit import CALIBRATE, box
from nose_report import rowmap
from nose_topology import OUT, WALL, INNER, CAP, mirror
from nose_views import CENTRES, SIDE, SPAN
from nose_scan import CREDIT,field,laplacian
from surface import normalize, normals, smooth
from mv_measure import read_json, rgb
from verify_nose import _glb

BOUNDS={"scan":(0.,1.4),"tissue":(0.,1.50),"curvature":(0.,1.45),
        "curl":(-.4,1.7),"lift":(-.4,1.5),"skew":(-.8,1.4),"teardrop":(-.5,1.65),
        "spread":(-.6,.6),"size":(-.16,.16),"eccentricity":(-.18,.18),
        "asymmetry":(0.,1.45),"roll":(-.6,.8),"shoulder":(-.6,1.25),
        "pinch":(-.15,1.10),"inferior":(-.65,.95),
        "arch":(-.45,1.25),"sill":(-.4,1.15),
        "under_tip":(-.6,.75),"reveal":(-.2,1.),"heel":(-.25,.95),"fairing":(0.,1.)}


def limits(c):
    if set(c)!=set(BOUNDS):
        raise ValueError("Incomplete or unknown V2 parameters")
    for k,(lo,hi) in BOUNDS.items():
        a=c[k]
        if isinstance(a,bool) or not isinstance(a,Real) or not np.isfinite(a) or not lo<=a<=hi:
            raise ValueError("Out of bounds: "+k)


def contours(root,key):
    image=rgb(root/"refs"/(key+".png"))
    if image.shape!=(1024,1536,3):
        raise ValueError("Incompatible study plate")
    ref,base={},{}
    for name in CALIBRATE:
        x,y,x1,y1=box(name)
        ref[name]=describe(image[y:y1,x:x1],name)
        base[name]=describe(rgb(root/"before"/key/(name+".png")),name)
        if not (ref[name]["ok"] and base[name]["ok"]):
            raise ValueError("Unable to measure "+name)
    return ref,base


def curvature_delta(p,ref,base):
    """Robustly fit arc-length matched differential coordinates in the Y/Z plane."""
    h=base["ruler_px"]*(1000.*SPAN)/SIDE
    def section(curve):
        c=np.asarray(curve["curve"])
        plane=np.c_[np.linspace(1.,-1.,len(c)),-c]*h
        arc=np.r_[0.,np.cumsum(np.linalg.norm(np.diff(plane,axis=0),axis=1))]
        mid=len(arc)//2
        u=np.r_[np.linspace(0,arc[mid],33),np.linspace(arc[mid],arc[-1],49)[1:]]
        return PchipInterpolator(arc,plane)(u)
    b,t=section(base),section(ref)
    # The initial control profile is sampled at uneven y intervals. Arc-length
    # correspondence also permits vertical motion under a nearly horizontal tip.
    normal=normalize(np.gradient(b,axis=0)[:,::-1]*[1.,-1.])
    residual=t-b
    offset=.85*normal*(normal*residual).sum(1)[:,None]+.15*residual
    d2=np.diff(np.eye(len(b)),n=2,axis=0)
    w=np.minimum(1.,2.4/np.maximum(np.linalg.norm(offset,axis=1),1.e-8))
    w[[0,32,-1]]+=6.
    curvature=d2@(t-b)
    D=d2.T@d2
    result=np.linalg.solve(np.diag(w)+11.*D+.04*np.eye(len(w)),
                           w[:,None]*offset+1.75*d2.T@curvature)
    result[32]=0.
    dist,ix=cKDTree(b).query(p[:,1:],k=8)
    a=np.exp(-np.minimum(100.,(dist/1.35)**2))
    a/=np.maximum(1.e-12,a.sum(1)[:,None])
    shift=(a[:,:,None]*result[ix]).sum(1)
    fade=smooth(6.5,1.4,abs(p[:,0]))*smooth(5.,1.4,dist[:,0])
    return np.c_[np.zeros(len(p)),shift*fade[:,None]],dict(
        fitted_samples=len(b),peak_mm=float(np.linalg.norm(result,axis=1).max()),
        mean_arc_offset_mm=float(np.linalg.norm(result,axis=1).mean()),
        reference_turn_deg=ref["turns_deg"],previous_turn_deg=base["turns_deg"])


def mapped_columns(p,controls,ref,base,rims):
    """Continuous mirrored chart with independent left/right terms and no angular seam."""
    x,y,z=p.T
    a,sign=abs(x),np.sign(x)
    dx=a-controls["spacing"]
    # Parameterize in the slanted rim plane, not in the image plane.
    dz=z-rims[2]
    dy=y-rims[1]
    pitch=controls["pitch_ratio"]
    across=controls["half_width"]
    rz=controls["half_length"]
    v=(dz+pitch*dy)/(1+pitch*pitch)/rz
    u=dx/across+controls["shear_ratio"]*v
    rho=np.hypot(u,v)
    depth=(dy-pitch*dz)/np.hypot(1.,pitch)
    inside=smooth(.04,.55,rho)*smooth(1.93,1.12,rho)*smooth(4.4,1.,abs(depth))
    inside*=smooth(1.1,3.9,a)
    U=u/np.maximum(rho,.01)
    V=v/np.maximum(rho,.01)
    def xyz(dx=0.,dy=0.,dz=0.):
        return np.stack(np.broadcast_arrays(sign*dx,dy,dz),axis=1)
    # Side-dependent variation comes from the image silhouettes. Use the
    # signed low-order spectrum and suppress small segmentation ripples.
    angular=np.zeros((2,48))
    for view,k in (("base",.65),("low",.35)):
        angular+=k*(np.array(ref[view]["curve"])-np.array(base[view]["curve"]))
    asym=(angular[1]-angular[0])*.5
    # Coordinates of describe(): outward is zero, down is pi/2.
    theta=np.arctan2(-dz-.45*dy,dx)
    theta0=np.arange(48)*2.*np.pi/48.
    def harmonics(signature):
        res=np.full(len(p),signature.mean())
        for j in range(1,5):
            c=np.exp(-1j*j*theta0)@signature/len(signature)
            res+=2.*np.real(c*np.exp(1j*j*theta))
        return res
    irregular=harmonics(angular.mean(0)-angular.mean())
    uneven=np.clip(harmonics(asym)*2*across*2,-.36,.36)
    radial=xyz(U,1.1*pitch*V,V)
    opening=inside[:,None]
    # Blend a tighter anterior rim into a wider posterior floor. The
    # bend follows the projected chord, offset from the skewed ellipse.
    chord=(U-.72*controls["shear_ratio"]*V)
    axes={
        "asymmetry":opening*radial*(sign*uneven)[:,None],
        "size":opening*xyz(dx,dy*.65,dz),
        "spread":opening*xyz(1.),
        "eccentricity":opening*xyz(dx,-.75*pitch*dz,-.85*dz),
        "teardrop":opening*(radial*np.clip(irregular*13.,-.45,.45)[:,None]+
                            xyz(-.41*U*V,.16*(U*U-.5),.31*(U*U-.5))),
        "pinch":opening*xyz(-U*smooth(-.60,.81,V),0.,.10*V),
        "inferior":opening*xyz(0.,-.23*U*U,.86*V),
        "curl":opening*xyz(0.,-1.24*chord*chord*V,.12*U*U),
        "lift":opening*xyz(0.,.56*V,0.),
        "skew":opening*xyz(-.5*V,.23*U,.14*U),
        "roll":opening*xyz(.18*V,U,.16*U)}
    def g(x0,y0,z0,w,h,d):
        return np.exp(-((a-x0)/w)**2-((y-y0)/h)**2-((z-z0)/d)**2)
    scale=controls["spacing"]/9.
    side=g(15.*scale,-5.,-10.5*scale,4.35,5.8,6.)
    lower=g(15.4*scale,-8.2,-14.*scale,3.75,3.7,4.85)
    crease=g(19.3*scale-.072*(y+4.)**2,-4.7,-18.*scale,1.74,5.5,4.)
    dome=g(3.,-2.,-1.3,4.9,5.,4.8)
    cleft=g(10.1*scale,-.9,-6.8,3.1,5.35,5.)
    philtrum=g(3.3,-13.,-14.8*scale,1.6,3.,4.)
    # Roll under the free edge at the front, continue into a rounded
    # base at the rear. Posterior flattening is confined to the alar fold.
    notch=g(11.7*scale,-5.7,-9.*scale,4.1,3.1,3.85)
    base_roll=g(14.2*scale,-8.0,-13.2*scale,4.7,4.4,4.2)
    fold=g(14.5*scale,-11.,-16.8*scale,4.5,1.65,3.4)
    axes["arch"]=xyz(-.35*notch,1.42*notch,-.36*notch)
    axes["under_tip"]=xyz(0.,-.47*g(0.,-5.8,-3.5,3.6,2.45,3.),
                          .50*g(0.,-4.,-3.,3.3,2.8,3.)-.45*g(0.,-11.,-15.,3.8,3.,5.))
    # A higher lateral arch exposes the lining in profile. Depress
    # its very front at the same time to preserve the frontal aperture.
    edge=g(12.4*scale,-6.2,-10.65*scale,3.,3.2,3.45)
    brow=g(9.*scale,-4.9,-7.2*scale,3.6,3.2,2.8)
    axes["reveal"]=xyz(-.24*edge,1.38*edge-.52*brow,-.35*edge)
    axes["heel"]=opening*xyz(-.94*smooth(.35,-.93,V)*smooth(.7,-.6,U),
                            .24*V,-.44*U)
    # Offset the alar volume loss caused by fairing on the actual surface.
    lower_roll=g(14.1*scale,-7.9,-12.8*scale,3.7,4.5,4.2)
    fullness=g(14.6*scale,-9.8,-15.*scale,3.85,2.75,3.5)
    apex=g(8.65*scale,-5.,-7.75*scale,2.45,3.3,3.1)
    axes["fairing"]=.56*xyz(-.55*lower_roll,-.82*lower_roll+1.05*apex,
                            .65*lower_roll+1.5*fullness)
    axes["sill"]=xyz(-.34*base_roll,-.24*base_roll+.28*fold,1.56*base_roll-.70*fold)
    # Give the lobule a lateral and inferior roll instead of swelling the
    # entire lower third. The subalar crease is recessed behind this roll.
    axes["tissue"]=xyz(.27*side+.40*lower-.10*crease+.18*dome,
                       -.19*side-1.03*lower-.15*dome,
                       .87*side+.65*lower-.54*crease-.46*cleft+.25*dome+.23*philtrum)
    axes["shoulder"]=xyz(.20*lower,.23*lower,
                         .94*g(13.1*scale,-5.1,-10.5,4.8,4.1,6.)-.77*cleft)
    return axes,inside


def _attribute(doc,bin_data,idx):
    item=doc["accessors"][idx]
    block=doc["bufferViews"][item["bufferView"]]
    if item["componentType"]!=5126 or item["type"]!="VEC3" or block.get("byteStride"):
        raise ValueError("Expected the AGE M1 packed vertex ABI")
    return np.frombuffer(bin_data,"<f4",item["count"]*3,
                         block.get("byteOffset",0)+item.get("byteOffset",0)).reshape(-1,3)


class Model:
    """Compiled chart. The source GLB is retained as a read-only byte string."""
    def load_chart(self,root,key,control_root=None):
        self.key=key
        previous=control_root or root.parent/"nose-v1"
        path=root/"before"/(key+".glb")
        controls=read_json(previous/"controls"/(key+".at"))["parameters"]
        mesh=_glb(path)[0]
        doc=path.read_bytes()
        self.original=doc
        size=struct.unpack_from("<I",doc,12)[0]
        self.doc=json.loads(doc[20:20+size])
        self.bin=doc[28+size:]
        self.prim=self.doc["meshes"][0]["primitives"][0]
        # Old world positions, no re-identification or scaling of the body.
        origin=1000.*np.array(CENTRES[key])
        points=mesh["p"].astype(float)*1000.-origin
        X,Y,Z=points.T
        m=(abs(X)<30)&(Y> -24)&(Y<28)&(Z> -15)&~(mesh["d"][2]!=0.).any(1)
        tris=mesh["tri"][m[mesh["tri"]].any(1)]
        self.rows=np.unique(tris)
        welded,self.unique,inv=np.unique(points[self.rows],axis=0,return_index=True,return_inverse=True)
        self.inv=inv.ravel()
        self.tri=self.inv[np.searchsorted(self.rows,tris)]
        ctr=points[(abs(X)<4)&(abs(Y)<17)]
        tip=ctr[ctr[:,2].argmax()].copy()
        tip[0]=0.
        self.p=p=welded-tip
        self.morph=mesh["d"][:,self.rows[self.unique]].astype(float)*1000.
        x,y,z=p.T
        self.norm=normals(p,self.tri)
        self.locked=smooth(27.,22.,abs(X[self.rows[self.unique]]))*smooth(-22.,-17.,Y[self.rows[self.unique]])
        self.locked*=smooth(24.,19.,Y[self.rows[self.unique]])*smooth(-12.,-6.,Z[self.rows[self.unique]])
        # Anterior soft tissue only. Contact surfaces, marked by graph
        # distance to the cavity, cannot be replaced by unobserved scan data.
        ring=rowmap()
        wall=np.r_[WALL,INNER,CAP]
        protected=np.r_[wall,mirror()[wall]]
        seeds=self.inv[np.searchsorted(self.rows,ring[protected])]
        L=laplacian(p,self.tri)
        support=np.zeros(len(p))
        support[seeds]=1.
        near=(L!=0).astype(float)
        reach=np.zeros(len(p))
        for _ in range(10):
            support=((near@support)>0).astype(float)
            reach+=support
        external=self.locked*smooth(9.,0.,reach)*smooth(-8.,-3.,y)
        external*=smooth(-.32,.4,self.norm[:,2])*smooth(25.,18.,abs(x))
        self.tip=tip
        self.exterior=external
        self.average=eye(len(p),format="csr")-L
        self.skin=smooth(10.,2.,reach)*self.locked*smooth(-13.,-7.,y)
        self.n0=[normals(p+d,self.tri) for d in [0.,*self.morph]]
        return L,controls,(points[ring[OUT]]-tip).mean(0)

    def __init__(self,root,key,source):
        L,controls,rim=self.load_chart(root,key)
        p,tip,external=self.p,self.tip,self.exterior
        x,y,z=p.T
        scan,scan_report=field(source,p,self.tri,self.norm,external)
        self.target,self.initial=contours(root,key)
        arc,arc_report=curvature_delta(p,self.target["profile"],self.initial["profile"])
        columns,_=mapped_columns(p,controls,self.target,self.initial,rim)
        # Protect the independently observed sagittal silhouette. Keep
        # donor features mainly on the dome flanks, bridge and alae.
        columns["scan"]=scan*(.035+.965*smooth(1.2,7.,abs(x)))[:,None]
        columns["curvature"]=arc
        self.summary=dict(registration=scan_report,curvature_fit=arc_report,
                          tip_mm=tip.tolist(),welded_rows=len(p),rim_center_mm=rim.tolist())
        self.axes={}
        # Shared elastic regularization of every shape direction. The
        # membrane resists stretch and the squared Laplacian resists bending.
        B=L.T@L
        weights=.94+5.*(1.-self.locked)
        system=diags(weights)+.27*B+.17*(B.T@B)
        rhs=np.column_stack([columns[k] for k in BOUNDS])
        smooth_field=spsolve(system.tocsc(),weights[:,None]*rhs).reshape(len(p),len(BOUNDS),3)
        for j,k in enumerate(BOUNDS):
            self.axes[k]=smooth_field[:,j]*self.locked[:,None]
        # Band limit the transfer in the coarse bridge and cheek regions.
        for _ in range(5):
            z=self.axes["scan"]
            self.axes["scan"]=(.48*z+.52*(self.average@z))*self.locked[:,None]
        # Protect the central sagittal strip after (not only before) diffusion.
        self.axes["scan"]*=smooth(2.4,6.,abs(x))[:,None]
        self.fair=(self.locked*smooth(-14.,-9.,y)*smooth(8.,-.5,y)*
                   smooth(22.,15.,abs(x))*smooth(2.,6.,abs(x))*smooth(-21.,-16.,p[:,2]))
        self.summary["axis_rms_mm"]={k:float(np.sqrt(np.mean(np.sum(a*a,axis=1))))
                                     for k,a in self.axes.items()}

    def displacement(self,params):
        limits(params)
        delta=sum(params[k]*self.axes[k] for k in BOUNDS)
        if params["fairing"]:
            # Regularize the final bent edge too. Smoothing just the
            # displacement leaves sharp corners from V1 in the silhouette.
            q=self.p+delta
            for _ in range(9):
                q+=.46*(self.average@q-q)*self.fair[:,None]
            delta+=params["fairing"]*(q-self.p-delta)
        if not np.isfinite(delta).all() or np.max(np.linalg.norm(delta,axis=1))>3.:
            raise ValueError("Excessive tissue displacement")
        return delta

    def build(self,params):
        return self.write_delta(self.displacement(params),CREDIT)

    def write_delta(self,delta,credit):
        if delta.shape!=self.p.shape or not np.isfinite(delta).all():
            raise ValueError("Invalid chart displacement")
        if not np.any(delta):
            return self.original
        data=bytearray(self.bin)
        attr=self.prim["attributes"]
        v=_attribute(self.doc,data,attr["POSITION"])
        v[self.rows]+=delta[self.inv]*.001
        # Rotate V1 shading normals by the change of the geometric normal.
        # Preserve the V1 lining's bent normals and expression deltas.
        old=_attribute(self.doc,self.bin,attr["NORMAL"])[self.rows].astype(float)
        normal=_attribute(self.doc,data,attr["NORMAL"])
        for j,(d,target) in enumerate([(0.,None),*zip(self.morph,self.prim["targets"])]):
            old_shade=old if target is None else old+_attribute(self.doc,self.bin,target["NORMAL"])[self.rows]
            a=self.n0[j][self.inv]
            b=normals(self.p+d+delta,self.tri)[self.inv]
            dot=(a*b).sum(1)[:,None]
            moving=self.locked[self.inv]>0
            if np.any(dot[moving]<.25):
                raise ValueError("Excessive normal deflection")
            axis=np.cross(a,b)
            cross=np.cross(axis,old_shade)
            rotated=normalize(old_shade+cross+np.cross(axis,cross)/np.maximum(.1,1.+dot))
            soft=rotated[self.unique]
            for _ in range(10):
                soft=normalize(soft+.45*self.skin[:,None]*(self.average@soft-soft))
            rotated=soft[self.inv]
            ids=self.rows[moving]
            if target is None:
                normal[ids]=rotated[moving]
            else:
                _attribute(self.doc,data,target["NORMAL"])[ids]=rotated[moving]-normal[ids]
        # Same neutral clay, UVs, animation, weights and materials as V1.
        doc=dict(self.doc,asset=dict(self.doc["asset"],copyright=self.doc["asset"]["copyright"]+" "+credit))
        encoded=json.dumps(doc,ensure_ascii=True,separators=(",",":")).encode("ascii")
        encoded+=b" "*(-len(encoded)%4)
        return (struct.pack("<4sIIII",b"glTF",2,28+len(encoded)+len(data),len(encoded),0x4e4f534a)
                +encoded+struct.pack("<II",len(data),0x004e4942)+data)

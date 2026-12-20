"""Non-parametric, image-guided fine reconstruction on a separately subdivided patch.

The scale of uncalibrated views is inherited from a registered AGE head.
No population vectors, candidate coefficients or reference textures are used.
"""
from pathlib import Path
import numpy as np
from scipy.sparse import diags
from scipy.sparse.linalg import spsolve
from scipy.ndimage import gaussian_filter1d

from gltf import emit
from mv_measure import rgb,read_json
from nose_basis import Chart
from nose_contours import describe
from nose_fit import CALIBRATE,VIEWS,box
from nose_measure import measure
from nose_soft import contours,curvature_delta
from nose_topology import split_patch
from nose_views import CENTRES
from surface import smooth, normalize
from verify import require
from verify_nose import _glb

SPEC=Path(__file__).with_name("nose_studies.at")
FINE_CREDIT="AGE V3 multi-view study. Subdivided image-constrained nasal relief with manual anchors."


def plate(path):
    pixels=rgb(path)
    require(pixels.shape==(1024,1536,3),"Invalid reference sheet")
    features,curves={},{}
    for v in VIEWS:
        x,y,r,b=box(v)
        slot=pixels[y:b,x:r]
        features[v]=measure(slot,v)
        if v in CALIBRATE:
            curves[v]=describe(slot,v)
    return features,curves


def refine(chart,out):
    """One conforming Loop pass, refining the lining too. Preserve old vertex IDs."""
    p=chart.prim
    attr=p["attributes"]
    def stream(i,width):
        acc=chart.doc["accessors"][i]
        block=chart.doc["bufferViews"][acc["bufferView"]]
        require(acc["componentType"]==5126 and not block.get("byteStride"),"Unexpected GLB")
        return np.frombuffer(chart.bin,"<f4",acc["count"]*width,
                             block.get("byteOffset",0)).reshape(-1,width).astype(float)
    original=_glb(chart.root/"before"/(chart.key+".glb"))[0]
    rows=[stream(attr["POSITION"],3),stream(attr["NORMAL"],3),stream(attr["COLOR_0"],3),
          stream(attr["TEXCOORD_0"],2),stream(attr["WEIGHTS_0"],4)[:,1:2]]
    for target in p["targets"]:
        rows.extend([stream(target["POSITION"],3),stream(target["NORMAL"],3)])
    x,y,z=((rows[0]-CENTRES[chart.key])*1000.).T
    weight=smooth(24.,20.,abs(x))*smooth(23.,15.,y)*smooth(-20.,-16.,y)*smooth(-10.,-5.,z)
    weight[(original["d"][2]!=0).any(1)]=0.
    d,tris,_=split_patch(np.column_stack(rows),original["tri"],weight)
    pos,ns=d[:,:3],normalize(d[:,3:6])
    controls=[(pos+d[:,i:i+3],normalize(ns+d[:,i+3:i+6])) for i in (12,18,24)]
    surface=pos,ns,*controls[0],d[:,6:9],d[:,9:11],d[:,11],tris
    out.parent.mkdir(exist_ok=True,parents=True)
    emit(out,chart.key,surface,original["pivot"],chart.doc["asset"]["copyright"],controls[1:])
    return len(rows[0]),len(d)


def radial_delta(p,rim,target,previous):
    """Least-squares displacement from the aperture sectors in three image planes."""
    a,y,z=p.T
    ox=abs(a)-rim[0]
    dy,dz=y-rim[1],z-rim[2]
    side=(a>=0).astype(int)
    directions=[]
    rhs=[]
    used=[]
    for name,angle,w in (("front",0.,.48),("low",30.,.87),("base",65.,1.)):
        if not target[name]["ok"]:
            continue
        used.append(name)
        s,c=np.sin(np.radians(angle)),np.cos(np.radians(angle))
        # A ray points outward in X, down in screen Y.
        yy=-c*dy-s*dz
        theta=np.arctan2(yy,ox)
        idx=theta*(48./(2.*np.pi))
        lo=np.floor(idx).astype(int)
        u=idx-lo
        dr=np.array(target[name]["curve"])-np.array(previous[name]["curve"])
        dr=gaussian_filter1d(dr,1.3,axis=-1,mode="wrap")
        distance=2.*rim[0]*((1.-u)*dr[side,lo%48]+u*dr[side,(lo+1)%48])
        directions.append(w*np.stack([np.sign(a)*np.cos(theta),-c*np.sin(theta),-s*np.sin(theta)],1))
        rhs.append(w*np.clip(distance,-1.55,1.55))
    require(len(directions)>=2,"Need at least two stable aperture observations")
    M=np.stack(directions,axis=1)
    b=np.stack(rhs,axis=1)
    lhs=M.transpose(0,2,1)@M+.24*np.eye(3)
    q=np.linalg.solve(lhs,M.transpose(0,2,1)@b[:,:,None])[:,:,0]
    rho=np.hypot(ox+.34*dz,dz)
    band=smooth(1.,2.6,rho)*smooth(8.,4.,rho)*smooth(4.2,1.15,abs(dy-.37*dz))*smooth(1.,4.,abs(a))
    return q*band[:,None],band,used


def sculpt(fine,spec,reference,previous):
    """Fit crest, tip and wings on the dense chart, with screened bending regularization."""
    p=fine.p
    x,y,z=p.T
    a=abs(x)
    k=fine.scale
    def g(cx,cy,cz,w,h,d):
        return np.exp(-((a-cx*k)/w)**2-((y-cy)/h)**2-((z-cz*k)/d)**2)
    profile,arc=curvature_delta(p,reference["profile"],previous["profile"])
    rings,band,used=radial_delta(p,fine.rim,reference,previous)
    # Shape ratios survive unknown magnification. Convert changes in
    # dimensionless proportions to bounded offsets in the common head chart.
    breadth=float(np.ptp(spec["outer"]))
    fraction=float(np.ptp(spec["tip_span"]))/breadth
    drop_ratio=(spec["column_y"]-spec["sill_y"])/breadth
    depth_change=reference["profile"]["curve"][-1]-previous["profile"]["curve"][-1]
    spread=breadth/reference["low"]["ruler_px"]
    lift=float(np.clip(14.*(drop_ratio-.032),-.27,2.25))
    width=float(np.clip((spread-1.93)*6.7,-1.55,1.6))
    fullness=float(np.clip((fraction-.505)*24.,-1.1,1.35))
    projection=float(np.clip(4.6*depth_change+.28*fullness,-2.55,2.25))
    retreat=max(0.,-depth_change-.047)
    projection-=3.1*retreat
    lift-=2.25*retreat
    tip=g(0.,-.8,-2.,8.,7.4,8.9)
    cushion=g(4.4,-1.4,-3.,5.5,5.35,6.5)
    ala=g(15.6,-5.9,-12.4,5.3,6.4,6.7)
    foot=g(14.2,-8.7,-14.1,4.9,3.5,4.38)
    column=g(0.,-6.,-7.,3.6,4.4,6.25)
    base=g(0.,-11.,-14.,5.4,3.4,5.1)
    arch=g(12.5,-6.,-10.,4.7,3.5,4.8)
    outer=g(18.4,-5.9,-16.4,2.55,5.,5.6)
    # Start from independent frontal point constraints and the sagittal profile.
    dx=(width*ala+.46*fullness*cushion+.12*foot+
        (.48*width-.18*fullness)*band)
    dy=-lift*(.88*tip+.22*column)+(.37+.53*lift)*arch-.46*foot
    # A short projection and a small anterior opening are compatible
    # with a long basal aperture. Reduce only the outer front reveal.
    dy-=2.7*retreat*g(11.,-6.,-10.,4.1,3.,3.3)
    dz=(projection*(tip-.12*base)+.40*fullness*cushion+.55*foot+
        .40*width*ala-.33*outer+.13*column)
    # Extend the measured dorsal correction to the two flanks.
    # Extrapolate the dorsal signal along the bridge. Ending the sampled
    # section abruptly at +1 ruler would leave a ridge at the last sample.
    crest_error=previous["profile"]["curve"][0]-reference["profile"]["curve"][0]
    lateral=g(0.,12.,-5.,6.8,9.,9.)
    dz+=(.40*projection+10.8*crest_error)*lateral
    # Taper the two ends off the columella and dorsum. They have no
    # neighbouring support outside of the tip-to-base measurement band.
    apical=smooth(-13.,-6.,y)*smooth(15.,4.,y)
    profile*=apical[:,None]
    dz+=(3.45*retreat-.25*depth_change)*base
    target=np.c_[np.sign(x)*dx,dy,dz]+.81*profile+1.14*rings
    # Measurement confidence decreases rapidly away from the measured edges.
    B=fine.L.T@fine.L
    confidence=.52+.75*band+1.3*np.exp(-(a/3.5)**2)
    lhs=diags(confidence+6.*(1-fine.locked))+2.5*B+2.35*(B.T@B)
    delta=spsolve(lhs.tocsc(),confidence[:,None]*target)*fine.locked[:,None]
    # A deep, strongly tilted opening can map a pair of image rays to
    # one 3-D edge. Relax large local gradients without shrinking the tip.
    a,b,c=fine.tri.T
    i=np.r_[a,b,c]
    j=np.r_[b,c,a]
    limits=.64*np.linalg.norm(p[j]-p[i],axis=1)
    for _ in range(60):
        jump=delta[j]-delta[i]
        amount=np.linalg.norm(jump,axis=1)
        over=np.flatnonzero(amount>limits)
        if not len(over):
            break
        step=jump[over]*(1.-limits[over]/amount[over])[:,None]
        ii,jj=i[over],j[over]
        adjust=np.zeros_like(p)
        np.add.at(adjust,ii,step)
        np.add.at(adjust,jj,-step)
        degree=np.bincount(np.r_[ii,jj],minlength=len(p))
        delta+=.49*adjust*fine.locked[:,None]/np.maximum(degree[:,None],1)
    delta=fine.diffuse(delta,3)*smooth(0.,.25,fine.locked)[:,None]
    d=np.linalg.norm(delta,axis=1)
    delta*=np.minimum(1.,4./np.maximum(1.e-6,d))[:,None]
    return delta,dict(aperture_views=used,profile=arc,source=spec,relative_tip_width=fraction,
                      wing_spacing=spread,column_drop_ratio=drop_ratio,depth_difference=depth_change,
                      peak_mm=float(np.linalg.norm(delta,axis=1).max()))


def prepare(root,letter):
    """Stage one high-density template independently of the statistical solve."""
    spec=read_json(SPEC)[letter]
    key=spec["actor"]
    low=Chart(root,key)
    folder=root/"teachers"/letter
    cache=folder/"before"/(key+".glb")
    if not cache.exists():
        refine(low,cache)
    # The V1 anatomical IDs and pitch originate in the same adult study.
    fine=Chart(folder,key,control_root=root.parent/"nose-v1")
    _,target=plate(root/"studies"/(letter+".png"))
    _,base=contours(root,key)
    delta,meta=sculpt(fine,spec,target,base)
    return low,fine,delta,meta

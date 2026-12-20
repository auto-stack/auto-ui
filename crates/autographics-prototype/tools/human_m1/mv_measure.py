"""Measure reference slots and AGE subject passes. Distances are unitless ratios."""
from hashlib import sha256
import json
from math import isfinite
from numbers import Real
from pathlib import Path

import numpy as np
from PIL import Image
from scipy import ndimage as nd

from face_observe import observe

FIT = ("face", "profile", "front", "side")
HOLDOUT = ("oblique", "back")
BANDS = {"shoulder":.20,"chest":.275,"waist":.365,"hip":.448,"knee":.72,"calf":.805}
HEAD = ("face","profile","oblique")
FRACTIONS = {"brow":.38, "bridge":.50, "ridge":.57, "tip":.665,
             "base":.72,"upper":.775,"lower":.84,"chin":.93}


def finite_value(v):
    return isinstance(v,Real) and not isinstance(v,bool) and isfinite(v)


def read_json(path):
    return json.loads(Path(path).read_text(encoding="utf8"))


def digest(path):
    return sha256(Path(path).read_bytes()).hexdigest()


def rgb(path):
    with Image.open(path) as image:
        return np.asarray(image.convert("RGB"))


def slots(root,manifest):
    """The Atom descriptor supplies sheet order, never measures or landmark positions."""
    cfg=read_json(manifest)
    if cfg.get("version")!=1:
        raise ValueError("Unknown layout version")
    layout=dict(sources={},people={})
    for plate in cfg["plates"]:
        name=plate["file"]
        if Path(name).name!=name or Path(name).suffix.lower()!=".png":
            raise ValueError("Invalid plate name")
        src="refs/"+name
        if digest(root/src)!=plate["sha256"]:
            raise ValueError("Reference changed: "+name)
        layout["sources"][src]=plate["sha256"]
        with Image.open(root/src) as image:
            w,h=image.size
        xs,ys=plate["x"],plate["y"]
        for edges,count,maximum in [(xs,len(plate["views"]),w),(ys,len(plate["rows"]),h)]:
            if (len(edges)!=count+1 or any(type(t) is not int for t in edges)
                    or not 0<=edges[0]<edges[-1]<=maximum or min(np.diff(edges))<75):
                raise ValueError("Invalid sheet boundaries")
        for i,key in enumerate(plate["rows"]):
            person=layout["people"].setdefault(key,{})
            for j,view in enumerate(plate["views"]):
                if not view:
                    continue
                if view not in FIT+HOLDOUT or view in person:
                    raise ValueError("Unknown or repeated view")
                person[view]=dict(src=src,box=[xs[j],ys[i],xs[j+1],ys[i+1]])
    for key,person in layout["people"].items():
        if set(person)!=set(FIT+HOLDOUT):
            raise ValueError(key+": incomplete required views")
    return layout


def region(a,box):
    if len(box)!=4 or not all(type(i) is int for i in box):
        raise ValueError("Use integer pixel coordinates")
    x0,y0,x1,y1=box
    if not (0<=x0<x1<=a.shape[1] and 0<=y0<y1<=a.shape[0]):
        raise ValueError("Out of bounds image slot")
    return a[y0:y1,x0:x1]


def component(mask):
    labels,count=nd.label(mask,np.ones((3,3)))
    if not count:
        raise ValueError("No silhouette")
    sizes=np.bincount(labels.ravel())[1:]
    return labels==1+np.argmax(sizes)


def reference_mask(a,body):
    """Fit a per-channel background from the border of the supplied matte plate."""
    if min(a.shape[:2])<75:
        raise ValueError("Reference slot too small")
    w=max(2,round(a.shape[1]*.027))
    f=a.astype(float)
    border=np.concatenate([f[:,:w],f[:,-w:]],axis=1)
    bg=np.median(border.reshape(-1,3),axis=0)
    # A bright extraneous object or busy background is not a valid matte.
    if np.median(np.abs(border-bg))>9 or bg.mean()>128:
        raise ValueError("Nonuniform or light background; use the specified studio layout")
    delta=nd.gaussian_filter(f,(.78,.78,0))-bg
    d=np.linalg.norm(delta,axis=2)
    noise=np.percentile(d[:,[0,1,-2,-1]],45)
    mat=d>max(10., min(noise*2.7,20.))
    if body:
        mat=nd.binary_closing(mat,iterations=2)
        raw=mat.copy()
        if bg.mean()<35:
            # Keep narrow valleys between trouser legs. A disk closing here
            # can displace a slim join or eliminate it entirely.
            raw=(f.mean(axis=2)-bg.mean())>max(10.,.16*bg.mean())
        # A graphite garment can be nearly the same tone as the matte. Bridge
        # only short gaps, never infer a whole missing body from isolated parts.
        mat=nd.binary_closing(mat,structure=np.ones((7,3)))
    obj=nd.binary_fill_holes(component(mat))
    if body:
        # Cast shadows can join both shoes and trick fill_holes into erasing
        # the entire inter-leg space. Preserve the actual lower silhouette.
        ys=np.flatnonzero(obj.any(axis=1))
        bottom=round(ys[0]+.49*np.ptp(ys))
        obj[bottom:] &= nd.binary_closing(raw,structure=np.ones((5,1)))[bottom:]
    if obj.sum()<.04*obj.size:
        raise ValueError("Insufficient visible subject")
    return obj


def silhouette(path,report,shot,key):
    """Only the subject pass that generated the visible-pixel count is accepted."""
    row,=[r for r in report["shots"] if r["name"]==shot]
    filename=row["subject_masks"][key]
    if not filename.startswith("masks/") or Path(filename).parent!=Path("masks"):
        raise ValueError("Unexpected mask source")
    with Image.open(path/filename) as im:
        if list(im.size)!=report["mask_size"]:
            raise ValueError("Mask extent mismatch")
        mask=np.asarray(im)[:,:,0]>128
    if int(mask.sum())!=row["subjects"][key]:
        raise ValueError("Mask no longer matches the AGE subject pass")
    return mask


def runs(row,minimum=1):
    edges=np.flatnonzero(np.diff(np.r_[0,row,0]))
    return [(int(a),int(b)) for a,b in edges.reshape(-1,2) if b-a>=minimum]


def body_shape(mask,view):
    rows=np.flatnonzero(mask.sum(1)>2)
    if len(rows)<130 or np.ptp(rows)<mask.shape[0]*.57:
        raise ValueError("Incomplete full-length subject")
    y0=int(rows[0])
    height=float(np.ptp(rows)+1)
    xs=np.nonzero(mask[y0+round(.055*height):y0+round(.14*height)])[1]
    center=float(np.median(xs))
    if not np.isfinite(center):
        raise ValueError("No head")
    def segments(t):
        row=mask[y0+int(height*t)]
        return runs(row,max(2,round(.007*height)))
    def sample(t,name):
        bars=segments(t)
        if not bars:
            return np.nan
        if view=="side" or name=="shoulder":
            return (bars[-1][1]-bars[0][0])/height
        if name in ("knee","calf"):
            if len(bars)!=2:
                return np.nan
            return float(np.mean([r-l for l,r in bars]))/height
        bar=min(bars,key=lambda b:abs((b[0]+b[1])*.5-center))
        return (bar[1]-bar[0])/height
    features,spread={},{}
    for name,level in BANDS.items():
        if name=="chest" and view!="side":
            level+=.017
        spread_radius=.006 if name=="shoulder" else .012
        vals=np.array([sample(level+t,name) for t in np.linspace(-spread_radius,spread_radius,11)])
        valid=vals[np.isfinite(vals)]
        if len(valid)<7:
            continue
        value=float(np.median(valid))
        bounds=(.024,.13) if name in ("knee","calf") else (
               (.055,.22) if view=="side" else ((.16,.37) if name=="shoulder" else (.103,.265)))
        scatter=float(np.ptp(np.percentile(valid,[15,85])))
        if bounds[0]<value<bounds[1] and scatter<.045:
            features[name]=value
            spread[name]=scatter
    if view!="side":
        widths=[sample(t,"head") for t in np.linspace(.035,.094,25)]
        w=float(np.nanpercentile(widths,87))
        if .06<w<.159:
            features["head_w"]=w
        # Posture anchors are measured independently of the torso spans.
        arm=[]
        for t in np.linspace(.36,.61,75):
            bars=segments(t)
            if len(bars)>=3 and bars[0][1]<center<bars[-1][0]:
                arm.append((bars[-1][1]-bars[0][0])/height)
        if len(arm)>=6:
            value=float(np.percentile(arm,94))
            if .265<value<.76:
                features["arm_span"]=value
        ankles=[]
        for t in np.linspace(.892,.932,17):
            bars=segments(t)
            if len(bars)==2 and bars[0][1]<center<bars[1][0]:
                ankles.append((sum(bars[1])-sum(bars[0]))*.5/height)
        if len(ankles)>8 and np.ptp(ankles)<.04 and .044<np.median(ankles)<.3:
            features["stance"]=float(np.median(ankles))
        separated=[]
        levels=np.arange(.442,.71,.003)
        for t in levels:
            bars=segments(t)
            separated.append(bool(len(bars)==2 and bars[0][1]<center<bars[1][0]
                                  and all(.024<(b-a)/height<.145 for a,b in bars)))
        for i in range(len(levels)-12):
            if sum(separated[i:i+12])>=11:
                if levels[i]<.60:
                    features["crotch_y"]=float(levels[i])
                break
    if len(features)<3:
        raise ValueError("Too few reliable section widths")
    return dict(ok=True,features=features,spread=spread,top=y0,height_px=height,
                center_px=center,ruler="height",view=view)


def side_shape(mask):
    """Left-facing contour registered to the nasal tip and crown-to-chin range."""
    y=np.flatnonzero(mask.sum(1)>2)
    if len(y)<110:
        raise ValueError("Missing profile")
    top=int(y[0])
    x=np.argmax(mask,axis=1).astype(float)
    right=mask.shape[1]-np.argmax(mask[:,::-1],axis=1)
    x=nd.gaussian_filter1d(x,max(1.,mask.shape[0]*.0028))
    span=len(mask)-top
    # A profile is valid only when the nose protrudes forward of the brow
    # and the chin can be separated from the throat in the same connected mask.
    start,end=top+round(.33*span),top+round(.596*span)
    nose=start+int(np.argmin(x[start:end]))
    width=float(np.percentile((right-x)[top+round(.18*span):nose+1],90))
    if width<.3*mask.shape[1] or width>1.74*(nose-top):
        raise ValueError("Unusable head width")
    aft=np.arange(nose+round(.189*width),min(len(mask),nose+round(.56*width)))
    rise=aft[x[aft]-x[nose]>.223*width]
    if not len(rise):
        raise ValueError("No chin transition")
    chin=int(rise[0]); height=chin-top
    if not .53<(nose-top)/height<.78:
        raise ValueError("No left-facing nose")
    features={"nose_y":float((nose-top)/height)}
    for tag,t in FRACTIONS.items():
        # Compare the contour on either side of the detected tip. The tip
        # itself is the horizontal origin, so it is not counted a second time.
        if tag=="tip":
            continue
        row=top+t/.665*(nose-top) if t<.665 else nose+(t-.665)/.335*(chin-nose)
        features[tag]=float((np.interp(row,np.arange(len(x)),x)-x[nose])/height)
    if features["bridge"]<.01 or max(abs(features[t]) for t in FRACTIONS if t!="tip")>.3:
        raise ValueError("Unstable profile orientation")
    return dict(ok=True,features=features,top=top,chin=chin,nose=[float(x[nose]),nose],
                height_px=float(height),ruler="profile_height",view="profile")


def measure(a,view,mask=None):
    if view in ("face","oblique"):
        return observe(a,view)
    if mask is None:
        mask=reference_mask(a,view!="profile")
    return side_shape(mask) if view=="profile" else body_shape(mask,view)


def references(root,layout,key,views):
    result={}
    for view in views:
        slot=layout["people"][key][view]
        path=root/slot["src"]
        if digest(path)!=layout["sources"][slot["src"]]:
            raise ValueError("Reference plate changed, review its layout")
        result[view]=measure(region(rgb(path),slot["box"]),view)
    return result


def renders(root,key,views):
    path=root/key
    report=read_json(path/"report.json")
    if not report["passed"]:
        raise ValueError("AGE render failed")
    result={}
    for view in views:
        if view in ("face","oblique"):
            result[view]=measure(rgb(path/(view+".png")),view)
        else:
            result[view]=measure(None,view,silhouette(path,report,view,key))
    return result

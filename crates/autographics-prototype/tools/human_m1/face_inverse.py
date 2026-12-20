"""Local, bounded inverse projection onto the current registered M1 surface.

Each column is a smooth displacement of the registered mesh. Its gain is in
millimetres. The Jacobian is evaluated in the actual AGE cameras, not in an
assumed orthographic pixel scale. The neutral detector output cancels the
fixed bias between vision landmarks and the closest surface samples.
"""
import numpy as np
from scipy.spatial import cKDTree
from scipy.optimize import least_squares

from sculpt import landmarks
from surface import smooth
from mv_measure import FRACTIONS, finite_value
from face_observe import _measure

LIMITS = dict(temple=3.0,mandible=3.8,chin_width=2.6,eye_spacing=2.1,eye_span=1.35,
              eye_lid=.85,brow=2.35,alar=1.75,nose_drop=2.3,mouth_span=2.5,
              mouth_drop=2.6,lip_height=.94,chin_drop=3.4,
              glabella=2.55,bridge=3.2,nose_tip=3.5,lip_forward=2.9,chin_forward=3.6)
AXES=tuple(LIMITS)
FRONT=("ipd","eye_width","eye_open","brow_height","nose_width","mouth_width",
       "lip_height","jaw_width","chin_width","eye_nose","eye_mouth","eye_chin")
SIDE=("nose_y","brow","bridge","ridge","base","upper","lower","chin")


def limits(key):
    return np.array(list(LIMITS.values()))*(.60 if key.startswith("c") else 1.)


def fields(head):
    v=head["v"]
    sx,y,z=v.T
    ax=np.abs(sx)
    eye=np.mean(head["eyes"],axis=0)
    eye_x=np.mean(np.abs(head["eyes"][:,0]))
    lip=v[520]
    tip=v[297]
    chin=v[780]
    soft=head["neck_blend"]
    front=smooth(eye[2]-.069,eye[2]-.015,z)
    plane=soft*front
    eye_y=y-eye[1]
    def gauss(t,r):
        return np.exp(-(t/r)**2)
    def band(point,w,h):
        return plane*gauss(sx,w)*gauss(y-point[1],h)
    nose=band(tip,.024,.020)
    mouth=band(lip,.038,.017)
    lower=plane*smooth(lip[1]+.01,chin[1]+.008,y)*smooth(chin[1]-.027,chin[1],y)
    orbit=plane*gauss(ax-eye_x,.020)*gauss(eye_y,.014)
    tip_depth=band(tip,.016,.015)
    # Avoid discontinuities at the mirror plane. Keep the nape and skull top fixed.
    data=np.zeros((len(v),3,len(AXES)))
    def col(name,index,d):
        data[:,index,AXES.index(name)] = d*.001
    sym=np.tanh(sx/.008)
    col("temple",0,soft*sym*smooth(.028,.066,ax)*gauss(eye_y,.087))
    col("mandible",0,sym*soft*smooth(.023,.053,ax)*gauss(y-lip[1]+.005,.032))
    col("chin_width",0,lower*sym*gauss(ax-.025,.018))
    col("eye_spacing",0,sym*orbit)
    col("eye_span",0,1.7*sym*orbit*np.tanh((ax-eye_x)/.013))
    col("eye_lid",1,1.28*orbit*np.tanh(eye_y/.004))
    col("alar",0,1.38*sym*nose)
    col("nose_drop",1,-nose)
    col("mouth_span",0,1.42*sym*mouth)
    col("mouth_drop",1,-mouth)
    col("lip_height",1,1.51*mouth*np.tanh((y-lip[1])/.008))
    col("chin_drop",1,-lower)
    col("glabella",2,plane*gauss(sx,.031)*gauss(eye_y-.025,.024))
    col("bridge",2,plane*gauss(sx,.014)*gauss(eye_y+.009,.022))
    col("nose_tip",2,tip_depth)
    col("lip_forward",2,mouth)
    col("chin_forward",2,lower)
    return data


def project(v,cam):
    eye=np.array(cam["eye"])
    forward=np.array(cam["target"])-eye
    forward/=np.linalg.norm(forward)
    right=np.cross(forward,[0.,1.,0.])
    right/=np.linalg.norm(right)
    up=np.cross(right,forward)
    local=(v-eye)@np.stack([right,-up,forward],axis=1)
    if np.any(local[:,2]<.1):
        raise ValueError("Invalid review camera")
    focal=540/np.tan(np.deg2rad(cam["fov"])*.5)
    return local[:,:2]*focal/local[:,2:]+np.array([440.,540.])


def correspond(v,basis,cam,xy,valid):
    # Weighted local interpolation on the visible half of the face.
    p=project(v[valid],cam)
    dist,ids=cKDTree(p).query(xy,k=6)
    w=1./(dist**2+4.)
    w/=w.sum(axis=1,keepdims=True)
    near=np.flatnonzero(valid)[ids]
    xyz=(w[:,:,None]*v[near]).sum(1)
    directions=(w[:,:,None,None]*basis[near]).sum(1)
    neutral=project(xyz,cam)
    def track(params):
        return xy+project(xyz+directions@params,cam)-neutral
    return track


def system(head,base,target,cameras,mask_scale):
    v=head["v"]
    basis=fields(head)
    eye=head["eyes"].mean(axis=0)
    visible=(head["neck_blend"]>.16)&(v[:,2]>eye[2]-.073)
    face=base["face"]
    if not face["ok"] or not target["face"]["ok"]:
        raise ValueError("Missing reliable frontal landmarks")
    point_names=list(face["points"])
    xy=np.array(list(face["points"].values()))
    track=correspond(v,basis,cameras["face"],xy,visible)
    outline=base["profile"]
    contour=["tip",*SIDE[1:]]
    height=outline["height_px"]/mask_scale
    nx,ny=np.array(outline["nose"])/mask_scale
    top=outline["top"]/mask_scale
    bottom=outline["chin"]/mask_scale
    profile_points=[]
    for name in contour:
        r=FRACTIONS[name]
        y=top+r/.665*(ny-top) if r<.665 else ny+(r-.665)/.335*(bottom-ny)
        x=nx+outline["features"].get(name,0.)*height
        profile_points.append([x,y])
    profile_points.append([nx+height*.16,bottom])
    profile=correspond(v,basis,cameras["profile"],np.array(profile_points),visible&(v[:,0]>=0))
    def model(params):
        q=dict(zip(point_names,track(params)))
        ruler=np.linalg.norm(q["cheek_l"]-q["cheek_r"])
        for suffix in ("l","r"):
            q["brow_"+suffix][1]-=params[AXES.index("brow")]*2.8
        a=_measure(q,ruler)
        line=profile(params)
        x0,y0=line[0]
        h=line[-1,1]-top
        return np.r_[[a[name] for name in FRONT], (y0-top)/h,(line[1:-1,0]-x0)/h]
    def vector(observations):
        return np.array([observations["face"]["features"][k] for k in FRONT]+
                        [observations["profile"]["features"][k] for k in SIDE])
    return model,vector(base),vector(target)


def fit(key,head,base,target,cameras,mask_scale=2,damping=1.):
    if not finite_value(damping) or not 0<=damping<=1:
        raise ValueError("Invalid damping")
    model,baseline,goal=system(head,base,target,cameras,mask_scale)
    cap=limits(key)
    # Empirical noise floors in ruler fractions. A side contour under hair
    # is less informative about vertical position than the frontal landmarks.
    sigma=np.array([.011,.010,.008,.011,.012,.012,.010,.019,.020,.013,.014,.019,
                    .022,.015,.011,.010,.011,.010,.010,.013])
    if key[0] in "cs":
        sigma[12]*=2.
        sigma[13]*=2.
    sigma[:12]/=max(.4,min(base["face"]["confidence"],target["face"]["confidence"]))
    ref=model(np.zeros(len(cap)))
    if not np.allclose(ref,baseline,atol=1e-6):
        raise ValueError("Projection is inconsistent with the observed baseline")
    def residual(unit):
        return np.r_[(model(cap*unit)-goal)/sigma,.65*unit]
    r=least_squares(residual,np.zeros(len(cap)),bounds=(-1.,1.),loss="soft_l1",
                    max_nfev=50,ftol=1e-7,xtol=1e-7)
    if not r.success or not np.isfinite(r.x).all():
        raise ValueError("No finite head solution")
    coeff=cap*r.x*damping
    return dict(key=key,version=1,coefficients_mm=dict(zip(AXES,coeff.tolist())),
                limits_mm=dict(zip(AXES,cap.tolist())),iterations=int(r.nfev),
                damping=damping,active_limits=[k for k,x in zip(AXES,r.x) if abs(x)>.99])


def apply(key,head,case,fit):
    if (type(fit["version"]) is not int or fit["version"]!=1 or fit["key"]!=key
            or set(fit["coefficients_mm"])!=set(AXES)
            or not all(finite_value(x) for x in fit["coefficients_mm"].values())):
        raise ValueError("Head controls do not match this actor")
    params=np.array([fit["coefficients_mm"][k] for k in AXES],float)
    if not np.isfinite(params).all() or np.any(np.abs(params)>limits(key)+1.e-8):
        raise ValueError("Head control out of bounds")
    h=dict(head)
    shift=fields(head)@params
    for k in ("v","mouth","smile"):
        if k in h:
            h[k]=head[k]+shift
    if not np.isfinite(shift).all() or np.max(np.linalg.norm(shift,axis=1))>.010:
        raise ValueError("Excessive head deformation")
    if abs(np.ptp(h["v"][:,1])-np.ptp(head["v"][:,1]))>1.e-6:
        raise ValueError("Head correction moved crown")
    def area(v):
        ring=v[head["faces"]]
        return np.cross(ring[:,2]-ring[:,0],ring[:,3]-ring[:,1])
    a,b=area(head["v"]),area(h["v"])
    if (a*b).sum(1).min()<=0:
        raise ValueError("Inverted head quad")
    h["eyes"],h["eye_radius"]=landmarks.eyes(h["v"])
    case=dict(case,brow_offset_mm=float(fit["coefficients_mm"]["brow"]))
    return h,case

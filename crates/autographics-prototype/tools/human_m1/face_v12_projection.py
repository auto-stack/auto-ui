"""Geometry-only AGE observer. Never detects a face or estimates landmarks from an AGE frame."""
from pathlib import Path
from functools import lru_cache
import numpy as np
from scipy.ndimage import gaussian_filter1d

from bake import shot
from mv_measure import read_json,digest,rgb,reference_mask
from nose_v5_mesh import parse,channel
from nose_views import CENTRES
from verify import require

SPEC=Path(__file__).with_name('face_v12.at')
PLAN=read_json(SPEC)
ACTORS=tuple(PLAN['actors'])
SIDE=1024
# Fixed V11 rows. X,Y,Z are in local mm until camera projection.
ROWS={'tip':297,'subnasale':5804,'upper_lip':467,'lower_lip':495,'seam':468,
      'mouth_l':435,'mouth_r':7803,'ala_l':288,'ala_r':7665,'chin':16432,
      'outer_l':28892,'outer_r':42525,'inner_l':7376,'inner_r':14501,
      'cheek_l':5794,'cheek_r':12931}


def inputs(work,k):
    base=work/'face-v11-lab'
    prior=base/'actors'/k
    spec=PLAN['actors'][k]
    checks=[(prior/m/(k+'.glb'),spec[m]) for m in ('bare','styled')]
    for path,sha in checks+[(prior/'bare/portrait.json',spec['rig']),
                            (prior/'bare/stage.age3d.at',PLAN['stage_sha256']),
                            (base/'runtime/age-asset.exe',PLAN['renderer_sha256'])]:
        require(digest(path)==sha,'Frozen V11 input mismatch '+str(path))
    return prior


def mesh(blob,k):
    d,b=parse(blob)
    m,=d['meshes']
    pr,=m['primitives']
    require(d['nodes'][0]['name']==k and not any(m['weights']),'Unexpected actor or default pose')
    r,w=d['animations'][0]['samplers']
    require(np.array_equal(channel(d,b,r['output'])[0],[0,0,0,1]) and
            not channel(d,b,w['output'])[:len(pr['targets'])].any(),'Projection needs a neutral first sample')
    p=channel(d,b,pr['attributes']['POSITION']).astype(float)*1000.-1000.*np.array(CENTRES[k])
    f=channel(d,b,pr['indices']).reshape(-1,3).astype(np.int32)
    require(np.isfinite(p).all() and f.min()>=0 and f.max()==len(p)-1,'Invalid face indices')
    return p,f


def rig(k,yaw):
    target=np.array(CENTRES[k])+[0.,.035,-.064]
    return dict(shot('angle'+str(yaw),yaw,0,target,1.35,11.8,0.),subjects=[k])


def matrix(k,cam):
    eye=(np.asarray(cam['eye'])-CENTRES[k])*1000.
    z=(np.asarray(cam['target'])-cam['eye'])
    require(np.isfinite(z).all() and np.linalg.norm(z)>0 and 0.<cam['fov']<180.,'Bad camera')
    z/=np.linalg.norm(z)
    x=np.cross(z,[0.,1.,0.])
    require(np.linalg.norm(x)>1.e-8,'Vertical camera')
    x/=np.linalg.norm(x)
    axes=np.column_stack([x,np.cross(z,x),z])
    return eye,axes,SIDE*.5/np.tan(np.radians(.5*cam['fov']))


def project(p,params):
    eye,axes,focal=params
    q=(p-eye)@axes
    z=q[...,2]
    require(np.isfinite(q).all() and np.min(z)>1.e-5,'Points behind camera')
    return SIDE*.5+q[...,:2]*(focal/z[...,None]),z


def edges(f):
    x=np.sort(np.vstack([f[:,[0,1]],f[:,[1,2]],f[:,[2,0]]]),axis=1)
    return np.unique(x,axis=0)


def intersections(xy,edge,ys):
    """Extreme triangle/scanline intersections at arbitrary subpixel rows."""
    a,b=xy[edge].transpose(1,0,2)
    require(np.all(np.diff(ys)>0.),'Rows must be increasing')
    lo=np.searchsorted(ys,np.minimum(a[:,1],b[:,1]))
    hi=np.searchsorted(ys,np.maximum(a[:,1],b[:,1]))
    n=hi-lo
    i=np.repeat(np.arange(len(a)),n)
    row=np.arange(len(i))+np.repeat(lo-n.cumsum()+n,n)
    x=a[i,0]+(ys[row]-a[i,1])*(b[i,0]-a[i,0])/(b[i,1]-a[i,1])
    left=np.full(len(ys),np.inf)
    right=-left.copy()
    np.minimum.at(left,row,x)
    np.maximum.at(right,row,x)
    require(np.isfinite(left).all() and np.isfinite(right).all(),'Contour leaves mesh')
    return np.stack([left,right],axis=1)


@lru_cache(maxsize=8)
def reference(work,k,kind):
    plate=work/'face-v9-lab/surface/refs/adult-face.png'
    require(digest(plate)==PLAN['plate_sha256'],'Changed reference plate')
    s=PLAN['actors'][k]['fields'][kind]
    x0,y0,x1,y1=s['box']
    mask=reference_mask(rgb(plate)[y0:y1,x0:x1],False)
    left=mask.argmax(1)+x0
    right=x1-mask[:,::-1].argmax(1)
    top,bottom=s['extent']
    valid=mask.any(1)
    lines=gaussian_filter1d(np.stack([left,right],axis=1).astype(float),.82,axis=0)
    u=(np.arange(len(mask))+.5+y0-top)/(bottom-top)
    middle=(u>.18)&(u<.34)
    require(valid[(u>.14)&(u<.97)].all(),'Reference matte discontinuity')
    center=float(np.median(lines[middle].mean(1)))
    keep=np.zeros(len(mask),bool)
    region=[]
    for name,(lo,hi) in PLAN['bands'][kind].items():
        active=(u>=lo)&(u<=hi)
        keep|=active
        region.extend([name]*int(active.sum()))
    return dict(u=u[keep],line=(lines[keep]-center)/(bottom-top),region=np.array(region),
                center=center,top=top,height=bottom-top,box=s['box'],
                eyes=(np.asarray(s['eyes'])-center)/(bottom-top))


def upper_frame(p,xy,edge):
    top=xy[:,1].min()
    chin=xy[ROWS['chin'],1]
    height=chin-top
    require(650.<height<980.,'Invalid projected head height')
    band=top+height*np.linspace(.18,.34,27)
    x=np.median(intersections(xy,edge,band).mean(1))
    return np.array([x,top,height])


def frame(k,angle,p,edge):
    cam=matrix(k,rig(k,angle))
    xy,_=project(p,cam)
    return upper_frame(p,xy,edge)


def yaw_calibration(work,k,p,f):
    """Infer only yaw, using the V11 skull cap and manually read pupil positions.

    Neither lower-cheek contours nor V12 geometry enter this calibration.
    """
    ref=reference(work,k,'oblique')
    active=p[:,1]>50.
    cap=edges(f[active[f].all(1)])
    # The optical vertex at the anterior pole is a repeatable geometrical
    # proxy for the centre of the neutral iris, independent of shading.
    doc,b=parse((work/'face-v11-lab/actors'/k/'bare'/(k+'.glb')).read_bytes())
    a=doc['meshes'][0]['primitives'][0]['attributes']
    uv=channel(doc,b,a['TEXCOORD_0'])
    eye=(abs(uv[:,0]-.8)<.031)&(abs(uv[:,1]-.125)<.031)
    require(eye.sum()==7168,'Frozen V11 optical chart changed')
    points=[]
    for side in (-1,1):
        ids=np.flatnonzero(eye&(p[:,0]*side>0.))
        idx=ids[np.argmax(p[ids,2])]
        points.append(idx)
    rows=[]
    lo,hi=PLAN['pose_deg']
    for angle in range(lo,hi+1):
        xy,_=project(p,matrix(k,rig(k,angle)))
        cx,y,h=upper_frame(p,xy,cap)
        guess=(xy[points,0]-cx)/h
        rows.append((angle,guess))
    def choose(delta):
        err=[float(np.mean((g-ref['eyes']-delta/ref['height'])**2)**.5) for a,g in rows]
        i=int(np.argmin(err))
        return dict(yaw=rows[i][0],eye_rmse_px=err[i]*ref['height'])
    solution=choose(0.)
    return dict(**solution,rows=list(map(int,points)),sensitivity_deg=[choose(s)['yaw'] for s in (-2.,2.)])


def kind_for(angle):
    return 'front' if angle==0 else 'profile' if angle==90 else 'oblique'


def line_residual(xy,edge,reg,ref,kind):
    cx,y0,h=reg
    trace=intersections(xy,edge,y0+ref['u']*h)
    errors=((trace-cx)/h-ref['line'])*100.
    # Only the far-side facial boundary is unoccluded by the ear and
    # neck on a left-facing head. The front uses both mandibular edges.
    return errors if kind=='front' else errors[:,:1],trace


def score(xy,edge,reg,ref,kind):
    diff,trace=line_residual(xy,edge,reg,ref,kind)
    err=abs(diff)
    regions={name:float(err[ref['region']==name].mean()) for name in np.unique(ref['region'])}
    return dict(mae_pp=float(err.mean()),p95_pp=float(np.percentile(err,95)),
                count=int(err.size),regions=regions,
                xy=np.round(trace,3).tolist(),signed_pp=np.round(diff,5).tolist())

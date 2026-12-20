"""V10. Train-only soft tissue corrections, binocular aim and speech targets (mm)."""
from functools import lru_cache
import numpy as np
from scipy.spatial.transform import Rotation

from face_v7_dense import AXIS,SIDE
from face_v8_eyes import UPPER,LOWER
from nose_report import rowmap
from nose_topology import mirror
from surface import smooth
from verify import require

NAMES=('jaw_open','expression_01','gaze','blink','look_down','look_up','viseme_o','viseme_i','viseme_m')
# Single absolute target per key, with linear transitions. No audio is synthesized.
BEATS=((5.25,4),(5.70,5),(6.05,None),(6.23,8),(6.50,6),(6.80,7),(7.10,0),
       (7.39,8),(7.65,None),(7.87,3),(8.10,None))


@lru_cache(maxsize=1)
def marks():
    ids=rowmap()
    side=mirror()
    pts={k:int(ids[v]) for k,v in AXIS.items()}
    for k,v in SIDE.items():
        pts[k+'_pos']=int(ids[v])
        pts[k+'_neg']=int(ids[side[v]])
    return pts


def aim(p,ball,uv,color,planar):
    """Fit only the spherical part, excluding the elevated cornea."""
    sockets={}
    centre=.60 if planar else .70
    for side in (-1,1):
        take=ball&(side*p[:,0]>0)
        pts=p[take]
        q=pts[pts[:,2]<np.median(pts[:,2])]
        fit,_,rank,_=np.linalg.lstsq(np.c_[2*q,np.ones(len(q))],(q*q).sum(1),rcond=None)
        c=fit[:3]
        radii=np.linalg.norm(q-c,axis=1)
        r=float(radii.mean())
        require(rank==4 and np.ptp(radii)<.002 and 12.<r<16.,'Invalid globe')
        uv[take]=[centre,.045]+(pts-c)[:,:2]*.002
        color[take]=[(r-12.)/4.,.33,.28]
        sockets[side]=(c,r)
    return sockets


def look(p,ball,delta,sockets,pitch,yaw):
    # Rotate both eyes around their own centres. The lids move through a
    # fraction of the original blink field, with no motion of the eyebrows.
    d=np.zeros_like(p)
    for side,(c,_) in sockets.items():
        eye=ball&(side*p[:,0]>0)
        rot=Rotation.from_euler('xy',[pitch,yaw],degrees=True)
        d[eye]=rot.apply(p[eye]-c)-(p[eye]-c)
    upper=smooth(-3.,3.,p[:,1]-np.mean([v[0][1] for v in sockets.values()]))
    d[~ball]+=delta[~ball]*((pitch/12.)*(.29*upper[~ball]-.21*(1.-upper[~ball])))[:,None]
    return d


def express(p,moves,skin,train):
    """Compact smooth partition of deviations from measured train medians.

    Use a broad displacement field, not independent point snapping. Neither
    eyelid contact nor the jaw hinge is inferred from the smoothed scans.
    """
    ids=marks()
    x,y,z=p.T
    seam=p[520,1]
    oral=skin*smooth(-52.,-16.,z)*smooth(12.,-7.,y)*smooth(-101.,-68.,y)*smooth(69.,44.,abs(x))
    for i,name in ((0,'au27'),(1,'au12')):
        anchors=['upper_lip','lower_lip','philtrum','subnasale']
        anchors+=[k for k in ids if k.startswith(('mouth_corner','cheek','fold','alar_outer'))]
        offset=np.zeros_like(p)
        weight=np.full(len(p),.13)
        for k in anchors:
            j=ids[k]
            sigma=16. if 'cheek' in k else 11.
            w=np.exp(-np.sum((p-p[j])**2,axis=1)/(sigma*sigma))
            error=np.asarray(train[name][k])-moves[i,j]
            offset+=w[:,None]*np.clip(error,-6.,6.)
            weight+=w
        # Fade in front of the rigid teeth. The correction is continuous
        # through UV splits and across the lip seam.
        correction=offset/weight[:,None]
        depth=smooth(-22.,-4.,z+.014*x*x)
        moves[i]+=(oral*depth*(.60 if not i else .76))[:,None]*correction
    # AU43 drives surrounding tissue only. The paired eyelid guides and
    # lower lash line retain their original contact constraints.
    for side,suffix in [(-1,'neg'),(1,'pos')]:
        j=ids['outer_eye_'+suffix]
        yy=p[UPPER[side][10],1]
        far=smooth(14.,21.,abs(x-p[LOWER[side][10],0]))
        w=skin*far*np.exp(-((x-p[j,0])/13.)**2-((y-yy)/14.)**2)*smooth(-40.,-15.,z)
        moves[3]+=w[:,None]*np.clip(train['au43']['outer_eye_'+suffix],-1.,1.)*.40
    for jaw,smile,width,advance,compress in ((.53,0.,-.27,3.15,.03),(.17,.55,.093,-.48,.08),
                                             (0.,0.,-.025,1.25,.24)):
        d=jaw*moves[0]+smile*moves[1]
        weight=skin*smooth(47.,21.,abs(x))*smooth(23.,8.,abs(y-seam))*smooth(-23.,-6.,z+.012*x*x)
        d+=weight[:,None]*np.c_[width*x,-compress*(y-seam),advance*np.exp(-(x/23.)**2)]
        yield d


def incisors(p,teeth,tongue,actor):
    """Six mandibular crowns with rounded incisal edges and gingival cuffs.

    Each cuff shares its ring with the crown. No intersecting gum proxy.
    """
    top=p[teeth]
    center=p[520,0]
    step=5.12 if actor=='f1' else 5.52
    bite=top[:,1].min()-.84
    depth=p[tongue,2].max()+4.05
    # height, half width / pitch, labial thickness, enamel fraction
    sections=[(0.,.25,.44,1.),(.24,.42,.83,1.),(.66,.48,1.15,1.),
              (2.5,.48,1.39,.94),(4.8,.42,1.31,.82),(5.3,.41,1.29,.69),
              (5.5,.476,1.44,.03),(6.2,.489,1.48,0.),(8.6,.484,1.28,0.),(9.,.37,.86,0.)]
    vertices,faces,paint=[],[],[]
    count=20
    for tooth in range(6):
        col=tooth-2.5
        start=len(vertices)
        for j,(h,w,t,e) in enumerate(sections):
            for i in range(count):
                theta=i*2*np.pi/count
                u,v=np.cos(theta),np.sin(theta)
                u=np.sign(u)*abs(u)**.68
                v=np.sign(v)*abs(v)**.68
                x=step*(col+u*w)
                z=depth-.036*x*x+t*v-.05*h
                y=bite-h+.003*x*x+.54*u*u*smooth(4.,5.3,h)
                vertices.append([x+center,y,z])
                paint.append((np.array([.40,.365,.287])*e+np.array([.20,.046,.042])*(1.-e))
                             *(1.-.12*abs(col)))
                if j:
                    a=start+(j-1)*count+i
                    b=start+(j-1)*count+(i+1)%count
                    faces.extend([[a,b,a+count],[b,b+count,a+count]])
        for ring,sign in [(start,-1),(len(vertices)-count,1)]:
            end=len(vertices)
            vertices.append(np.mean(vertices[ring:ring+count],axis=0))
            paint.append(paint[ring])
            for i in range(count):
                faces.append([end,ring+i,ring+(i+sign)%count])
    return np.array(vertices),np.array(faces),np.array(paint)

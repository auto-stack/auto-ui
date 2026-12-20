"""V8 registered orbital charts, independent lid closure and procedural eye details.

All shapes use V7 head coordinates (mm). The unmodified ocular shells and
original gaze delta stay addressable. Contact guides are on the *actual* mesh,
ordered from inner to outer corner. The new inserts are built before subdivision.
"""
import numpy as np
from scipy.interpolate import PchipInterpolator
from face_v7_eyes import socket
from surface import smooth
from verify import require


UPPER={1:[14501,42537,14506,42543,14508,42530,14496,42523,14489,42522,14490,42524,
          14495,42529,14494,42528,14493,42527,14492,42525],
       -1:[7376,28904,7381,28910,7383,28897,7371,28890,7364,28889,7365,28891,
           7370,28896,7369,28895,7368,28894,7367,28892]}
LOWER={1:[42532,14497,14498,42533,14499,14515,42541,14504,42540,14505,42542,14507,
          42544,14509,42545,14510,42546,14511,42538,14503,42539],
       -1:[28899,7372,7373,28900,7374,7390,28908,7379,28907,7380,28909,7382,
           28911,7384,28912,7385,28913,7386,28905,7378,28906]}


def charts(m):
    globe=(m.moves[2]!=0.).any(1)
    for sign in (-1,1):
        side=m.x*sign>0
        ball=side&globe
        require(ball.sum()==2560,'Expected V7 eyeball')
        centre,r=socket(m.p[ball])
        axes=np.array([sign,1.,1.])
        p=(m.p-centre)*axes
        u,l=UPPER[sign],LOWER[sign]
        for rows in (u,l):
            require(m.head[rows].all() and (np.diff(p[rows,0])>0.).all() and
                    p[rows,2].min()>5.,'Misregistered lid guides')
        yield sign,ball,centre,r,axes,p,u,l


def curve(p,rows,x):
    q=p[rows]
    return PchipInterpolator(q[:,0],q)(x.clip(q[0,0],q[-1,0]))


def iris(n):
    x,y,z=n.T
    a=np.arccos(z.clip(-1.,1.))
    phi=np.arctan2(y,x)
    base=np.interp(a,[0.,.136,.149,.23,.318,.37,.409,.423,.459,.60,1.5],
                   [.001,.001,.014,.031,.037,.023,.010,.016,.29,.33,.25])
    grain=.19*np.sin(43*phi+3*a)+.17*np.sin(29*phi-6*a)+.12*np.sin(71*phi+4*a)
    base*=1.+grain*smooth(.146,.19,a)*smooth(.416,.33,a)
    base*=1.-.71*smooth(-.07,.31,y)
    base*=1.-.37*smooth(.48,.8,abs(x))
    # Baked softbox reflection in the moving iris chart, not a view-dependent BRDF.
    source=smooth(.115,.084,abs(x+.038))*smooth(.058,.038,abs(y-.103+.014*x))
    base+=(.20*source*(1.-.46*smooth(.78,1.,np.cos(x*108)))+
           .083*np.exp(-((x-.112)/.048)**2-((y+.14)/.021)**2))*smooth(.9,.96,z)
    return base[:,None]*[1.,.99,.97]


def move(q,dy):
    """Rotate each sagittal slice over its own centre without narrowing the eye."""
    x,y,z=q.T
    z2=np.sqrt(np.maximum(.001,z*z-2*y*dy-dy*dy))
    return np.stack([0.*x,dy,z2-z],1)


def eyes(m):
    delta,smile,blink=np.zeros((3,*m.p.shape))
    color=m.rest_colors.copy()
    metrics={}
    female=m.actor=='f1'
    for sign,ball,c,r,axes,p,u,l in charts(m):
        color[ball]=iris((m.p[ball]-c)/r)
        brow=(~m.head)&(~(m.moves[2]!=0.).any(1))&(m.x*sign>0.)&(p[:,1]>6.)&(m.z>-40.)&(m.a<62.)
        require(brow.sum()==630,'Unregistered brow')
        bx,by,bz=p[brow].T
        t=(bx-bx.min())/np.ptp(bx)
        row=np.rint(t*89).astype(int)
        centre=np.bincount(row,weights=by)/np.bincount(row)
        v=by-centre[row]
        delta[brow,1]=(.06 if female else .18)*v-.75*smooth(.51,.03,t)+.42*smooth(.4,.85,t)
        grain=.018*np.sin(229*t+1.1*v)+.022*np.cos(121*t+v*1.67)
        color[brow]=(.81*color[brow]+grain[:,None]+.022).clip(.019,.31)
        take=m.head&(abs(p[:,0])<18.)&(abs(p[:,1])<15.)&(p[:,2]>3.)
        x,y,z=p[take].T
        upper=curve(p,u,x)[:,1]
        lower=curve(p,l,x)[:,1]
        reach=smooth(17.,11.,abs(x))*smooth(3.,7.,z)*smooth(14.,7.,abs(y))
        high=smooth(-1.5,1.5,y-.12*x+.3)
        # Tighten the lower arc, soften the outer corner and add a tarsal fold.
        dy=reach*((1.-high)*(.82 if female else .55)*np.exp(-((x+1.8)/7.8)**2)-
                  high*(.38 if female else .20)*np.exp(-((x-2.)/8.)**2)-.42*smooth(6.,12.,x))
        q=p[take]+move(p[take],dy)
        fold=reach*np.exp(-((y-upper-3.6)/.94)**2)*smooth(r+1.,r+3.,np.linalg.norm(q,axis=1))
        q[:,2]-=.29*fold
        delta[take]=(q-p[take])*axes
        color[take]*=(1.-.31*fold-.31*reach*np.exp(-((y-upper)/.58)**2))[:,None]
        rest=p+delta*axes
        top=curve(rest,u,x)[:,1]
        bottom=curve(rest,l,x)[:,1]
        # Collapse the open interval about a gently bowed contact line. A
        # strictly positive slope keeps the inner lid walls in their own order.
        t=smooth(13.8,11.55,x)*smooth(-12.7,-10.15,x)*smooth(3.,7.5,z)
        seam=.24*top+.76*bottom
        yy=q[:,1]
        bound=np.clip(yy,bottom-.15,top+.06)
        travel=.977*(seam-bound)*t*smooth(14.,.1,abs(yy-bound))
        closed=q+move(q,travel)
        blink[take]=(closed-q)*axes
        # Mild narrowing still leaves the original cheek driver intact.
        smile[take]=.065*blink[take]
        sample=np.linspace(-8.,8.,65)
        def gap(points):
            return curve(points,u,sample)[:,1]-curve(points,l,sample)[:,1]
        final=rest+blink*axes
        slots=gap(final)
        metrics['pos' if sign>0 else 'neg']=dict(radius_mm=r,neutral_mm=float(gap(rest)[32]),
            smile_mm=float(gap(rest+(m.moves[1]+smile)*axes)[32]),blink_mm=float(slots[32]),
            min_gap_mm=float(slots.min()),max_gap_mm=float(slots.max()),
            shell_drift_mm=float(np.abs(np.linalg.norm(final[u+l],axis=1)-np.linalg.norm(rest[u+l],axis=1)).max()))
    return delta,smile,blink,color,metrics


def extras(m,delta,smile_extra,blink_delta):
    """Tapered, curved lash ribbons and a thin tear line driven by the same lids."""
    vertices=[]
    faces=[]
    colors=[]
    start=0
    female=m.actor=='f1'
    def strip(points,width,rgb,axis,reverse):
        nonlocal start
        n,k=points.shape[1:3]
        vertices.append(np.stack([points-width[...,None]*axis,points+width[...,None]*axis],3).reshape(4,-1,3))
        i=np.arange(n*k).reshape(n,k)[:,:-1].ravel()*2+start
        tri=np.vstack([np.stack((i,i+1,i+2),1),np.stack((i+2,i+1,i+3),1)])
        faces.append(tri[:,::-1] if reverse else tri)
        colors.append(np.repeat(rgb.reshape(-1,3),2,axis=0))
        start+=n*k*2
    for sign,ball,c,r,axes,p,u,l in charts(m):
        rng=np.random.default_rng(182+sign)
        poses=[m.p+delta+v for v in [0.,m.moves[0],m.moves[1]+smile_extra,blink_delta]]
        def trace(rows,x):
            # Fixed source barycentric coordinates prevent sliding between poses.
            return np.array([curve(np.column_stack((p[:,0],v[:,1:])),rows,x) for v in poses])
        for upper,count in [(True,106),(False,50)]:
            t=(np.arange(count)+rng.uniform(.07,.93,count))/count
            x=-9.8+20.8*t
            rows=u if upper else l
            root=trace(rows,x)
            root[:,:,0]=sign*x+c[0]
            root[:,:,2]+=.76 if upper else .58
            phase=np.linspace(0.,1.,6)[None,:]
            length=(5.45 if female else 4.15) if upper else 2.55
            length=length*(.42+.58*np.sin(t*2.65))*rng.uniform(.72,1.13,count)
            size=length[:,None]*phase
            spread=(.73*t-.12+rng.uniform(-.14,.14,count))[:,None]
            tilt=rng.uniform(-.11,.09,count)[:,None]
            rise=tilt+(.59*phase-.22 if upper else -.68+.20*phase)
            path=np.stack([sign*spread*size,rise*size,(1.-.19*phase)*size],2)
            v=root[:,:,None,:]+path
            if upper:
                v[-1,:,:,1]-=.54*size
                v[-1,:,:,2]-=.12*size
            width=(.079 if upper else .048)*(.12+.88*(1.-phase)**.8)*rng.uniform(.7,1.2,(count,1))
            shade=.017+.044*phase**2+rng.uniform(0.,.028,(count,1))+(0. if upper else .06)
            strip(v,width,shade[...,None]*[1.,.98,.93],np.array([1.,-.36*sign,0.]),not upper)
        x=np.linspace(-10.,10.,85)
        line=trace(l,x)[:,None,:,:]
        line[:,:,:,0]=c[0]+sign*x
        line[:,:,:,2]+=.63
        line[:,:,:,1]-=.08
        wet=(.27+.27*np.cos(x*.91)**10)*smooth(11.,7.,abs(x))+.12
        strip(line,.073*smooth(10.4,8.,abs(x))[None,:],wet[None,:,None]*[1.,1.,.99],np.array([0.,1.,0.]),sign>0)
    v,j,s,b=np.concatenate(vertices,axis=1)
    return v,np.vstack(faces),np.vstack(colors),j-v,s-v,np.zeros_like(v),b-v

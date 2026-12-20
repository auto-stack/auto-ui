"""Local face fields in registered head millimetres. The same map moves every oral insert."""
import numpy as np
from scipy.ndimage import gaussian_filter1d
from surface import smooth,normalize
from face_v8_eyes import UPPER,LOWER,curve
from verify import require


def g(x,scale):
    return np.exp(-(x/scale)**2)


def vermilion(a,u):
    t=a/25.7
    bow=1.4*g(a-5.4,3.5)-.65*g(a,3.4)
    span=np.sqrt(np.maximum(0.,1.-t*t))
    return (7.6+bow)*span-u,u+9.1*span


def oral(p,seam,female):
    x,y,z=p.T
    a=abs(x)
    u=y-seam
    active=(a<56.)&(abs(u)<33.)&(z>-60.)
    q=p[active].copy()
    x,y,z=q.T.copy()
    a=abs(x)
    u=y-seam
    # Widen the vermilion vertically, shorten the long upper-lip interval.
    # The smooth compact support applies to the entire oral cavity, teeth and
    # tongue. Do not independently translate two banks in near contact.
    region=smooth(56.,26.,a)*smooth(-60.,-20.,z)*smooth(-33.,-12.,u)*smooth(22.,6.,u)
    q[:,1]+=region*((3.45 if female else 2.05)+.108*u-.32*g(a-15.,3.5)*g(u,2.7))
    q[:,0]-=region*x*(.084 if female else .036)
    # Recess both mouth corners and round the paired tubercles. Fade before
    # the inner wall, where an additional surface roll would narrow the lumen.
    edge,low=vermilion(a,u)
    support=region*smooth(21.,14.,a)*smooth(-7.,-1.,z+7.*(a/25.)**2)
    q[:,2]+=support*(.21*g(edge-.5,1.4)+.54*g(u-3.2,3.0)*g(a-5.3,4.2)
                     +.32*g(u+5.,3.2)*g(a-7.,5.4)-.14*g(a-23.,4.)*g(u,4.))
    out=p.copy()
    out[active]=q
    return out


def lips(p,seam,color,skin):
    x,y,z=p.T
    a=abs(x)
    u=y-seam
    up,low=vermilion(a,u)
    reach=skin*smooth(27.,21.,a)*smooth(-9.,-2.,z+8.*(a/25.)**2)
    band=reach*smooth(-.68,.80,up)*smooth(-1.,.85,low)
    crease=.34*g(u,.74)+.19*g(a-21.,4.)*g(u,2.4)
    pigment=.055+.115*smooth(-3.,4.,u)+.038*np.cos(2.3*x+u*.3)*g(u+4.,3.)
    color*=1.-(band*(pigment+crease))[:,None]
    color+=.012*(reach*g(up+.65,.90))[:,None]
    color*=1.-(.054*reach*g(a,1.8)*g(u-11.,3.6))[:,None]


def lid_delta(p,skin,detail,sockets,female,color):
    # Evaluate the moving region on every expression. Shared geometric
    # positions on UV borders receive exactly the same correction.
    d=np.zeros_like(p)
    for side in (-1,1):
        c,r=sockets[side]
        axes=np.array([side,1.,1.])
        take=(skin|detail)&(abs(p[:,0]-c[0])<23.)&(abs(p[:,1]-c[1])<16.)&(p[:,2]>-27.)
        local=(p-c)*axes
        x,y,z=local[take].T
        top=curve(local,UPPER[side],x)[:,1]
        low=curve(local,LOWER[side],x)[:,1]
        outer=smooth(6.,10.,z)*smooth(22.,13.,abs(x))*smooth(16.,8.,abs(y))
        folds=g(y-top-3.06,.85)*smooth(17.,11.,abs(x))
        trough=g(y-low+3.9,1.55)*smooth(15.,10.,abs(x))
        # Change the lateral outline and the lower arc with a single smooth
        # transform. No independent stretching of intersecting inner surfaces.
        dx=(.031 if female else .041)*x*outer
        dy=outer*(.062*y+.12*g(x-2.,6.3)-.012*x)
        # Respect the eyeball by rotating the inner rim on its sagittal section.
        radius=np.sqrt(x*x+y*y+z*z)
        near=smooth(r+2.25,r+.28,radius)*smooth(5.,8.,z)
        dz=near*np.clip(-(x*dx+y*dy)/np.maximum(6.,z),-.63,.46)
        dz+=outer*(1.-near)*(-.13*folds-.08*trough+.21*g(y-low+1.7,1.45))
        d[take]=np.c_[dx,dy,dz]*axes*smooth(9.7,6.4,abs(x))[:,None]
        d[take,1]+=(.59-.89*g(x,6.8))*smooth(4.8,9.,z)*smooth(9.9,6.,abs(x))*smooth(2.,-2.,y)*smooth(15.,8.,abs(y))
        shadow=(.27*folds+.12*trough+.19*g(y-top-.62,1.15)+.08*g(y-low+.2,.64))
        color[take]*=(1.-outer*shadow*skin[take])[:,None]
    return d


def feather_brow(ids,p,color,normals,actor):
    """Soften the former hard eyebrow boundary with a graded hair bed."""
    require(len(ids)==630,'Expected a 90 x 7 eyebrow ribbon')
    # Moving bristles sit above the bed. The support geometry is unchanged.
    t=np.repeat(np.linspace(0.,1.,90),7)
    v=np.tile(np.linspace(-1.,1.,7),90)
    cover=smooth(0.,.15,t)*smooth(1.,.72,t)*(.50+.5*g(v,.65))
    dark=.115 if actor=='f1' else .066
    color[ids]=(.344-(.344-dark)*cover)[:,None]*[1.,.995,.98]
    base=normals[ids].reshape(90,7,3)
    soft=gaussian_filter1d(base.mean(1),3.,axis=0)
    normals[ids]=normalize(.16*normals[ids]+.84*np.repeat(soft,7,axis=0))


def bristles(ids,side,actor,poses,normals):
    """Tapered brow fibres sampled in the (length, width) bed chart for every pose."""
    rng=np.random.default_rng(3801+side)
    count=250 if actor=='f1' else 305
    t=(np.arange(count)+rng.uniform(.12,.88,count))/count
    start=rng.uniform(-1.,.24,count)
    end=np.minimum(1.32,start+rng.uniform(.52,1.30,count)+.43*smooth(.24,.02,t))
    middle=(start+end)*.5+.11
    step=np.array([0.,.5,1.])
    length=rng.uniform(.045,.115,count)*smooth(.015,.32,t)+.018
    u=np.minimum(.998,t[:,None]*(1.-length[:,None])+step*length[:,None])
    v=np.c_[start,middle,end]
    def sample(data):
        values=data[ids].reshape(90,7,3)
        a,b=u*89.,(v+1.)*3.
        i,j=np.clip(a.astype(int),0,88),np.clip(b.astype(int),0,5)
        m,n=(a-i)[...,None],(b-j)[...,None]
        return ((1.-m)*((1.-n)*values[i,j]+n*values[i,j+1])+
                 m*((1.-n)*values[i+1,j]+n*values[i+1,j+1]))
    n=normalize(sample(normals).reshape(-1,3)).reshape(count,3,3)
    pick=sample(poses[0])
    tangent=np.gradient(pick,axis=1)
    across=normalize(np.cross(n,tangent).reshape(-1,3)).reshape(count,3,3)
    width=rng.uniform(.047,.090,(count,1,1))*np.array([.81,1.,.13])[None,:,None]
    lift=rng.uniform(.055,.185,(count,1,1))*np.array([.8,1.4,.9])[None,:,None]
    offset=lift*n
    half=width*across
    skin=[]
    for pose in poses:
        q=sample(pose)+offset
        skin.append(np.stack([q-half,q+half],axis=2).reshape(-1,3))
    tri=np.array([[0,2,1],[2,3,1],[2,4,3],[4,5,3]])
    faces=(np.arange(count)[:,None,None]*6+tri).reshape(-1,3)
    n=np.repeat(n.reshape(-1,3),2,axis=0)
    hue=rng.uniform(.023,.11,(count,1))*(1.35 if actor=='f1' else .93)
    hue=hue+(.11*smooth(.17,.0,t)+.09*smooth(.86,1.,t))[:,None]
    rgb=np.repeat(hue*[1.,.98,.94],6,axis=0)
    return np.array(skin),faces,n,rgb

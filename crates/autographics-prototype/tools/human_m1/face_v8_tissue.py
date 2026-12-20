"""Continuous cranial, jaw, oral and perioral adjustments in head space."""
import numpy as np

from surface import smooth
from verify import require


def settle_brows(m,p):
    """Project each ribbon to the current underlying skin, preserving row order."""
    from scipy.spatial import cKDTree
    brow=(~m.head)&~(m.moves[2]!=0).any(1)&(m.y>34.)&(m.a<62.)&(m.z>-40.)
    require(brow.sum()==1260,"Brow layout changed")
    skin=m.head&(m.y>30.)&(m.y<72.)&(m.z>-42.)
    tri=p[m.f[skin[m.f].all(1)]]
    point=p[brow,:2]
    _,idx=cKDTree(tri[:,:,:2].mean(1)).query(point,k=128)
    a,b,c=tri[idx].transpose(2,0,1,3)
    e=b-a
    g=c-a
    def det(u,v):
        return u[:,:,0]*v[:,:,1]-u[:,:,1]*v[:,:,0]
    d=point[:,None,:]-a[:,:,:2]
    disc=det(e,g)
    u=det(d,g)/np.where(abs(disc)>1e-8,disc,1.)
    v=det(e,d)/np.where(abs(disc)>1e-8,disc,1.)
    inside=(disc>1e-8)&(u>=-1e-6)&(v>=-1e-6)&(u+v<1.000001)
    surface=np.where(inside,a[:,:,2]+u*e[:,:,2]+v*g[:,:,2],-np.inf).max(1)
    require(np.isfinite(surface).all(),"Brow projected off the face")
    p[brow,2]=surface+.31
    return p


def arch(m):
    """Round the incisal silhouette and move central and lateral surfaces independently."""
    d=np.zeros_like(m.p)
    colors=m.rest_colors.copy()
    for part in np.unique(m.component[m.teeth]):
        ids=m.component==part
        pos=m.p[ids]
        midpoint=.5*(pos.max(0)+pos.min(0))
        radius=.5*np.ptp(pos,axis=0)
        u,v,w=((pos-midpoint)/radius).T
        k=int(abs(midpoint[0])//(2.*radius[0]))
        require(k in (0,1,2),"Incisor map")
        t=(1.-v)*.5
        # Round the corners, soften the emergence profile and prevent
        # widening the seams between adjacent teeth near the cutting edge.
        x=-.09*t**3*u**3
        y=(.57*u**4+.16*t-.12)*t**2+[-.14,.17,.38][k]
        z=.29*(1.-.83*u*u)*smooth(-.5,.8,w)-.31*t**4-.09*k
        d[ids]=np.stack([x,y,z],1)
        enamel=(.197-.013*k-.030*abs(u)**4-.08*smooth(-.43,.82,v)+.015*np.exp(-((v+.77)/.16)**2))
        colors[ids]=enamel[:,None]*[1.,.979,.94]
    return d,colors


def sculpt(m,c,eyes):
    female=m.actor=="f1"
    a,x,y,z=m.a,m.x,m.y,m.z
    g=lambda x,s:np.exp(-(x/s)**2)
    tissue=m.head*smooth(-82.,-74.,y)*smooth(-91.,-38.,z)
    outer=smooth(17.,39.,a)
    jaw=tissue*g(y+42.,22.)*smooth(76.,56.,a)*smooth(9.,34.,a)
    chin=tissue*smooth(-45.,-70.,y)*g(a,32.)*smooth(-54.,-14.,z)
    cheek=tissue*g(a-43.,19.)*g(y+9.,17.)*outer
    temple=tissue*g(a-66.,16.)*g(y-43.,31.)
    forehead=smooth(40.,69.,y)*smooth(140.,99.,y)*g(a,46.)*smooth(-53.,-17.,z)*m.head
    side=m.sign
    d=np.zeros_like(m.p)
    d[:,0]=side*(c["jaw"]*jaw+c["chin_span"]*chin*smooth(0.,19.,a)+c["cheek"]*.58*cheek-.51*temple)
    d[:,1]=-c["chin"]*chin-.24*c["chin"]*jaw
    d[:,2]=c["forehead"]*forehead+c["cheek"]*cheek-c["recede"]*chin
    brow=(~m.head)&~(m.moves[2]!=0).any(1)&(m.y>34.)&(m.a<62.)&(m.z>-40.)
    d[brow,1]=c["brow"]
    globe=(m.moves[2]!=0.).any(1)
    orbit=m.head*smooth(7.,16.,a)*smooth(63.,46.,a)*smooth(8.,17.,y)*smooth(68.,47.,y)*smooth(-43.,-26.,z)
    orbit[globe|brow]=1.
    d[:,0]+=c["orbital"]*m.sign*orbit
    # Keep the oral banks on one smooth flow. All motion vanishes before
    # the anchor at subnasale. Contact geometry is checked after refinement.
    u=y-m.seam
    t=a/m.width
    front=m.head*smooth(-8.,-2.,z+8.*t*t)*smooth(1.09,.83,t)
    low=front*g(u+4.,4.)*smooth(1.,-1.5,u)
    upper=front*g(u-3.7,2.6)*smooth(.0,1.6,u)
    bow=.4*g(a-5.2,3.6)+.53*g(a,3.2)
    d[:,2]+=upper*bow*c["roll"]-low*c["lower"]
    d[:,1]+=c["lift"]*front*g(u,6.6)
    d[:,1]-=.22*low+.08*upper
    # Increase the height of the vermilion, model the mental sulcus.
    d[:,2]-=.42*g(u+12.,2.25)*g(a,13.)*front
    d[:,1]+=.19*upper
    smile=np.zeros_like(d)
    smile[:,1]=.41*cheek-.17*low+.11*upper
    smile[:,2]=.45*cheek+.17*upper+.25*low
    jaw_open=np.zeros_like(d)
    jaw_open[:,2]=.16*low
    dental,enamel=arch(m)
    d+=dental
    color=eyes.copy()
    color[brow]*=.87
    color[m.teeth]=enamel[m.teeth]
    throat=m.tongue
    color[throat]*=[1.08,.97,.93]
    # Vermilion shading avoids coloring the oral cavity, which is a distinct
    # UV region even though its seam is welded to the head.
    upper_border=7.75+.9*g(a-5.7,3.5)-.60*g(a,3.3)
    scale=np.sqrt(np.maximum(.0,1.-t*t))
    edge=(upper_border*scale-u)
    band=smooth(-1.1,1.25,edge)*smooth(-1.,1.,u+9.2*scale)
    lip=front*band*smooth(.016,.12,color[:,0])
    hue=np.stack([1.-.035*lip,1.-.106*lip,1.-.093*lip],axis=1)
    color*=hue
    color*=1.-.11*(front*g(u,.78))[:,None]
    color+=.013*(front*g(edge+.75,.83))[:,None]
    return d,jaw_open,smile,np.clip(color,.001,1.)

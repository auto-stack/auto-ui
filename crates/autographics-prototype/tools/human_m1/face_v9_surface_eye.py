"""V9 corneal cap and head-on iris precomputation on the moving eye surface."""
import numpy as np
from surface import smooth,normalize
from verify import require


def cap(unit,r):
    """Smooth cap with zero slope at the limbus. Coordinates in millimetres."""
    q=unit*r
    x,y,z=q.T
    rr=6.12**2
    profile=np.maximum(0.,1.-(x*x+y*y)/rr)*(z>0.)
    sag=.73*profile**2
    slope=4.*.73*profile/rr
    # The analytic normal follows the derivative of the added sag, rather
    # than relying on the uneven angular sampling of the original sphere.
    n=normalize(unit+np.column_stack([x*slope,y*slope,0.*x])*unit[:,2:])
    q[:,2]+=sag
    return q,n


def snell(points,n,r):
    """Trace head-on rays into a virtual iris plane. No per-pixel refraction."""
    c=n[:,2]
    eta=1./1.376
    root=np.sqrt(1.-eta*eta*(1.-c*c))
    direction=(eta*c-root)[:,None]*n
    direction[:,2]-=eta
    t=np.maximum(0.,points[:,2]-(r-2.48))/np.maximum(.1,-direction[:,2])
    return (points+t[:,None]*direction)[:,:2]


def pigment(q,n,r):
    x,y=snell(q,n,r).T
    y-=.71
    a=np.hypot(x,y)
    angle=np.arctan2(y,x)
    streak=.18*np.sin(angle*23.+.84*a)+.13*np.cos(angle*12.-1.22*a)
    iris=np.interp(a,[0.,1.33,1.71,2.19,3.9,4.53,4.95,5.22,5.64],
                    [.001,.002,.011,.019,.027,.016,.007,.015,.265])
    iris*=1.+streak*smooth(1.5,2.4,a)*smooth(5.,4.,a)
    white=.262-.057*smooth(5.6,11.5,abs(x))
    val=iris+(white-iris)*smooth(5.15,5.77,a)
    val*=1.-.65*smooth(-.8,3.8,y)
    # Soft pupil catchlight. The changing GGX specular is supplied by AGE.
    glint=np.exp(-((x+1.33)/.50)**2-((y-.62)/.44)**2)
    dot=np.exp(-((x-1.31)/.25)**2-((y+.93)/.22)**2)
    val+=.40*glint+.035*dot
    val=np.where(q[:,2]>0,val,.21)
    return val[:,None]*[1.,.99,.97]


def cornea(points,turned,center,r):
    matrix=np.linalg.lstsq(points-center,turned-center,rcond=None)[0]
    require(np.max(abs(matrix.T@matrix-np.eye(3)))<2.e-5,'Non-rigid source gaze')
    q,n=cap(normalize(points-center),r)
    pigment_values=pigment(q,n,r)
    pivot=center-[0.,0.,.59]
    return q+pivot,q@matrix+pivot,n,n@matrix,pigment_values

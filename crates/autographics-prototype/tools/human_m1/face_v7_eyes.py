"""Orbicularis, lid folds, brows and ocular reflectance in the registered AGE head.

Coordinates are in model millimetres. The cornea and gaze buffers are never
translated. The two authored morphs keep the same ball centre, unlike a planar
warp of the eyelids. Painted iris detail follows the existing gaze rotation.
"""
import numpy as np

from surface import smooth
from verify import require


def socket(sphere):
    """Recover the analytic eyeball from its surface, independent of row order."""
    centre=sphere.mean(axis=0)
    p=sphere-centre
    solution,_,rank,_=np.linalg.lstsq(np.column_stack((2.*p,np.ones(len(p)))),
                                     (p*p).sum(1),rcond=None)
    centre+=solution[:3]
    r=np.linalg.norm(sphere-centre,axis=1)
    require(rank==4 and np.ptp(r)<.002 and 11.<r.mean()<16.,"Invalid V6 globe")
    return centre,float(r.mean())


def iris(norm):
    """Radial limbus, pupillary margin and an upper-lid falloff on clay eyes."""
    x,y,z=norm.T
    angle=np.arccos(z.clip(-1.,1.))
    phi=np.arctan2(y,x)
    base=np.interp(angle,[0.,.15,.17,.32,.405,.43,.46,.49,.52,.69,2.],
                         [.003,.003,.021,.038,.019,.012,.078,.24,.36,.39,.36])
    band=smooth(.15,.18,angle)*smooth(.45,.38,angle)
    streak=.16*np.cos(22*phi+.8)+.13*np.sin(31*phi+2.*angle)+.09*np.sin(9*phi+.43)
    base*=1.+band*streak
    base*=1.-.68*smooth(.01,.36,y)
    base*=1.-.39*smooth(.52,.86,abs(x))
    # Two low-energy vertex glints in the source ocular chart.
    glint=.42*np.exp(-((x+.081)/.056)**2-((y-.091)/.045)**2)
    glint+=.071*np.exp(-((x-.115)/.037)**2-((y+.124)/.027)**2)
    base+=glint*smooth(.94,.98,z)
    return base[:,None]*np.array([1.,.99,.97])


def polar_move(p,dx,dy):
    """Tangent travel on nested spherical shells. Preserve radial contact."""
    u=p.copy()
    u[:,0]+=dx
    u[:,1]+=dy
    return u*(np.linalg.norm(p,axis=1)/np.linalg.norm(u,axis=1))[:,None]-p


def tissue(local,female):
    """Inner corner, tarsal fold, tear trough and a smile cheek pad."""
    x,y,z=local.T
    # x points outwards in both local charts.
    g=lambda u,r:np.exp(-(u/r)**2)
    reach=smooth(22.,15.,abs(x))*smooth(-2.,6.,z)*smooth(-23.,-15.,y)*smooth(23.,15.,y)
    pocket=g(y,8.)*g(x,15.)*reach
    spread=1.74*np.tanh(x/7.7)*g(y,6.5)*g(x,17.)*reach
    upper=smooth(-1.9,2.,y-.10*x)
    inner=g(x+9.1,4.1)*g(y+1.,4.)*reach
    outer=g(x-10.,4.6)*g(y-1.,4.)*reach
    down=(.13 if female else .95)*upper
    # Lower arc rounds down centrally, tapering toward both canthi.
    neutral_y=pocket*(-down-.94*(1.-upper)*g(x-.8,6.1))+.12*inner+.48*outer
    rest=polar_move(local,spread-.66*inner,neutral_y)
    lid=4.67-.039*(x-1.3)**2
    cheek=g(x-3.3,11.)*g(y+10.7,5.5)*reach
    cushion=reach*g(x,10.3)*g(y+7.1-.015*(x-1.)**2,1.94)
    trough=reach*g(x,11.)*g(y+9.45-.015*(x-1.)**2,1.5)
    fold=g(y-lid-2.15,1.04)*g(x,10.7)*reach*upper
    # Outer details stay outside the lid margin. No offset at the contact ring.
    envelope=smooth(.95,2.8,np.linalg.norm(local,axis=1)-14.)
    rest[:,2]+=envelope*(.38*cushion-.175*trough-.21*fold)
    # Lower-lid lift and restrained upper-lid convergence under orbicularis action.
    closing=1.-upper
    lift=pocket*(2.25*closing-.86*upper)+.63*outer
    smile=polar_move(local+rest,.32*outer,lift)
    smile[:,1]+=envelope*(.97*cheek+.16*cushion)
    smile[:,2]+=envelope*(.68*cheek+.19*cushion-.13*trough)
    # Lash root, lower wet rim and upper crease use the neutral orbital chart.
    roots=g(y-lid,1.22)*g(x,12.8)*reach*upper
    wet=g(y+4.37-.019*(x-1.)**2,.89)*g(x,12.)*reach*closing
    fade=1.-.72*roots-.27*fold-.24*wet-.12*trough-.13*outer+.045*cushion
    return rest,smile,fade


def brow_tone(p,female):
    """The original ribbon is anchored to the same facial motion."""
    x=p[:,0]
    t=(x-x.min())/np.ptp(x)
    row=np.rint(t*89).astype(int)
    v=p[:,1].copy()
    lo=np.full(90,np.inf)
    hi=-lo.copy()
    np.minimum.at(lo,row,v)
    np.maximum.at(hi,row,v)
    require(((hi-lo)>.01).all(),"Unregistered brow")
    v=2.*(v-lo[row])/(hi[row]-lo[row])-1.
    fade=.75*smooth(.25,.01,t)+.58*smooth(.69,1.,t)+.89*v**4
    # Bias strands towards the tail and break up regular sampling on the grid.
    grain=.021*np.sin(t*207.-4.*v+np.sin(145*t))+.018*np.cos(t*131.-4.7*v+np.sin(53*t))
    return np.clip((.074 if female else .045)+.26*fade+grain,.018,.41)


def eyes(model):
    """Return neutral and expression offsets, vertex colors and numeric evidence."""
    p=model.p
    neutral=np.zeros_like(p)
    smile=np.zeros_like(p)
    color=model.rest_colors.copy()
    globe=(model.moves[2]!=0.).any(1)
    female=model.actor=="f1"
    evidence={}
    for sign in (-1.,1.):
        side=(model.x*sign>0.)
        ball=globe&side
        require(ball.sum()==2560,"Expected one HM08 sphere per side")
        centre,r=socket(p[ball])
        color[ball,:3]=iris((p[ball]-centre)/r)
        brow=(~model.head)&(~globe)&side&(model.y>centre[1]+6.)&(model.z>-40.)&(model.a<62.)
        require(brow.sum()==630,"Unexpected brow chart")
        axes=np.array([sign,1.,1.])
        skin=model.head&side&(model.y>10.)&(model.z>centre[2]-2.)&(model.a>7.)
        take=(skin|brow)&(np.abs(model.y-centre[1])<23.)&(np.abs(model.a-abs(centre[0]))<24.)
        local=(p[take]-centre)*axes
        base,mobile,shade=tissue(local,female)
        neutral[take]=base*axes
        smile[take]=mobile*axes
        color[take,:3]*=shade[:,None]
        color[brow,:3]=brow_tone(p[brow]*axes,female)[:,None]
        x,y,z=local.T
        radial=np.linalg.norm(local,axis=1)
        ring=(abs(x)<3.)&(z>0.)&(abs(radial-r)<.67)
        top=ring&(y>0.)&(y<6.)
        bottom=ring&(y<0.)&(y>-6.)
        require(top.any() and bottom.any(),"Missing eyelid ring")
        def opening(v):
            q=v[:,1]
            return float(q[top].min()-q[bottom].max())
        old_move=model.moves[1][take]
        def gap(q):
            return float(np.max(abs(np.linalg.norm(q[ring],axis=1)-radial[ring])))
        evidence["neg" if sign<0 else "pos"]=dict(
            radius_mm=r,neutral_v6_mm=opening(local),neutral_v7_mm=opening(local+base),
            expression_v6_mm=opening(local+old_move),expression_v7_mm=opening(local+old_move+base+mobile),
            rest_radial_drift_mm=gap(local+base),driver_radial_drift_mm=gap(local+base+mobile),
            upper_lid_expression_mm=float(mobile[top,1].mean()),
            lower_lid_expression_mm=float(mobile[bottom,1].mean()))
    require(np.isfinite(color).all() and not neutral[globe].any() and not smile[globe].any(),
            "Eye motion leaked into rigid globe")
    return neutral,smile,color,evidence

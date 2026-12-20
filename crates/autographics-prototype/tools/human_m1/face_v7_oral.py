"""Calibrated lip banks, rigid incisors and independent tongue retraction."""
import numpy as np
from scipy.sparse import coo_matrix
from scipy.sparse.csgraph import connected_components

from surface import smooth
from verify import require
from verify_nose import _crosses

# Nominal mm in the head frame. A shared field keeps opposing banks ordered.
def tongue(m):
    a,b=m.f.ravel(),np.roll(m.f,1,axis=1).ravel()
    _,cc=connected_components(coo_matrix((np.ones(len(a),np.uint8),(a,b)),shape=(len(m.p),)*2),
                              directed=False)
    tip=(np.bincount(cc)[cc]==392)&(~m.teeth)&(m.a<18.)&(m.y<-27.)&(m.z>-31.)
    require(tip.sum()==392 and not m.head[tip].any(),"Unregistered tongue")
    return tip


def zones(m):
    x,y,z,a=m.x,m.y,m.z,m.a
    t=a/m.width
    u=y-m.seam
    arch=np.exp(-((a-5.7)/3.7)**2)
    roll=6.5+1.7*arch-.5*np.exp(-(x/2.8)**2)
    scale=np.sqrt(np.maximum(0.,1.-t*t))
    upper=roll*scale
    lower=(9.0-.8*t)*scale
    exposed=m.head*smooth(-6.,-1.,z+8.*t*t)*smooth(1.06,.85,t)
    verm=exposed*smooth(upper+1.1,upper-.85,u)*smooth(-lower-1.15,-lower+1.,u)
    return u,t,arch,exposed,verm


def mouth(m,tongue_mask,params):
    x,y,z,a=m.x,m.y,m.z,m.a
    u,t,arch,visible,lip=zones(m)
    # Vertically slide the complete seam on a broad support. The central
    # tubercle and bilateral high points define a shallow M in frontal view.
    front=m.head*smooth(-17.,-8.,z+5.*t*t)
    zone=smooth(1.31,.84,t)*smooth(-18.,-7.,u)*smooth(15.,6.,u)*front
    upper=smooth(-8.,-3.,m.moves[0][:,1])
    center=np.exp(-(x/3.75)**2)
    valley=np.exp(-((a-12.5)/5.6)**2)
    bend=.45*arch-.43*center-.46*valley+.43*np.exp(-((a-21.)/3.5)**2)
    bend*=params.get("bow",1.)
    dy=(bend*np.exp(-(u/5.8)**2)-params["drop"]*(1.-.35*t*t))*zone
    # Individual triangles span the wave of the lip even when matched
    # vertices maintain order. Account for their linear interpolation.
    dy+=.065*(2.*upper-1.)*zone*smooth(1.05,.79,t)*np.exp(-(u/2.25)**2)
    # Broad support at subnasale, zero at and above the nose. Leave the
    # silhouette's anchor independent from the projected lip border.
    base=smooth(m.sn-2.1,m.sn-5.6,y)*smooth(-.5,2.1,u)*smooth(-5.,.1,z)*m.head
    phil=np.exp(-(a/8.3)**2-((y-m.sn+6.4)/5.0)**2)
    peak=np.exp(-(a/11.5)**2-((u-6.)/4.9)**2)
    dz=base*(params["lip"]*peak+params["channel"]*phil)
    dz+=visible*((.40*center+.28*arch)*np.exp(-((u-2.6)/2.6)**2)
                 +.47*np.exp(-((u+4.6)/3.6)**2)*(1.-t**2)
                 -.21*np.exp(-(u/1.4)**2))
    delta=np.stack([.22*t*m.sign*zone,dy,dz],1)
    e=params["smile"]
    # Raise and retract the commissures while the lower bank relaxes in
    # the middle. Leave the entire jaw-open range independently animatable.
    pull=np.exp(-((a-m.width+.6)/7.1)**2-(u/7.2)**2)*front
    arc=np.exp(-(a/15.4)**4)*smooth(-13.,-6.,z)*smooth(13.,3.,abs(u))*m.head
    expr=e*np.stack([.94*m.sign*pull,1.63*pull+arc*(2.65*upper-1.2),-.73*pull+.33*upper*arc],1)
    jaw=np.zeros_like(m.p)
    jaw[:,2]=(.36*upper-.20)*zone
    # Translate all six teeth as one rigid unit. Locate by the foremost
    # incisor relative to head space, independent of V6 protrusion.
    bite=-10.6 if m.actor=="m1" else -11.7
    delta[m.teeth]=[0.,-.58,bite-z[m.teeth].max()-params["clearance"]]
    # Tongue has its own rest, expression and jaw offsets. Do not deform it
    # with the lip curve even when the front row approaches the mouth.
    delta[tongue_mask]=[0.,-2.9,bite-6.5-z[tongue_mask].max()-params["clearance"]]
    expr[tongue_mask]=[0.,-.8,-.7]
    # As the lower lip descends during a smile the seal wave straightens.
    expr[:,1]-=e*(1.-upper)*bend*np.exp(-(u/5.8)**2)*zone
    jaw[tongue_mask]=[0.,1.4,1.5]
    return delta,jaw,expr


def mouth_color(m,color,tongue_mask):
    x,y,z,a=m.x,m.y,m.z,m.a
    u,t,arch,visible,lip=zones(m)
    result=color.copy()
    # Vermilion border, wet line, longitudinal furrows. No lighting in albedo.
    grooves=(.5+.5*np.cos(3.08*x+.71*np.sin(.85*x)+.17*u*np.sin(x*.71)))**6
    local=visible*smooth(13.,9.,abs(u))*smooth(.045,.17,color[:,0])
    top=smooth(-1.4,2.6,u)
    border=(6.6+1.7*arch)*np.sqrt(np.maximum(0.,1.-t*t))
    ridge=np.exp(-((u-border-.50)/1.1)**2)
    pigment=.402+ridge*.048-.055*np.exp(-(x/2.5)**2)*smooth(4.,9.,u)
    pigment-=lip*(.123+.026*top+.037*grooves+.073*np.exp(-(u/.94)**2))
    pigment-=.079*np.exp(-((t-.95)/.12)**2-(u/2.3)**2)
    tint=pigment[:,None]*np.array([1.,.988,.963])
    result+=(tint-color)*local[:,None]
    incisor=m.teeth
    enamel=.26-.10*smooth(5.,21.,a[incisor])-.06*smooth(2.,8.,u[incisor])
    result[incisor]=enamel[:,None]*[1.,.968,.916]
    result[tongue_mask]=[.044,.036,.035]
    return result


def contact_report(m,tongue_mask,p,jaw,smile,fractions):
    # The same V6 anatomy picks triangles for both versions. Include all
    # teeth and tongue triangles, inner lip surfaces and the lower vestibule.
    skin=m.head&(m.a<32.)&(m.y<-17.)&(m.y>-64.)&(m.z>-45.)
    f=m.f[(skin|tongue_mask|m.teeth)[m.f].all(1)]
    parts=(m.teeth.astype(int)+2*tongue_mask)[f[:,0]]
    names=("skin_skin","skin_teeth","skin_tongue","teeth_teeth","teeth_tongue","tongue_tongue")
    reports=[]
    for j,e in fractions:
        tri=(p+j*jaw+e*smile)[f]
        pairs=_crosses(tri)
        a,b=np.sort(parts[pairs],axis=1).T
        hits=np.bincount(np.array([0,2,3])[a]+b,minlength=6)
        reports.append(dict(jaw=j,smile=e,counts=dict(zip(names,hits.tolist())),total=int(hits.sum())))
    return reports

"""V4 nasal subunit rig. Distances are millimetres in the welded neutral chart."""
import numpy as np
from scipy.interpolate import CubicSpline
from scipy.sparse import coo_matrix,diags
from scipy.sparse.csgraph import dijkstra
from scipy.sparse.linalg import spsolve
from scipy.spatial import cKDTree

from nose_basis import Chart
from nose_shape3 import paths
from nose_views import MACRO
from nose_portrait import portrait
from surface import smooth
from verify import require

CREDIT="AGE V4. Local cartilage guides, aperture and sill reconstruction, near-skin shading."
LIMITS=dict(medial=(-1.,1.15),lateral=(-.95,1.6),dome=(-1.65,1.9),flare=(-1.5,1.9),
            crease=(-.7,1.35),sill=(-1.3,1.6),brace=(-1.,1.45),aperture=(-.20,.22),
            taper=(-.9,1.28),oblique=(-1.,1.55),pitch=(-1.5,1.5),keel=(-1.,1.25),
            lobule=(-1.1,1.8),hook=(-1.5,2.),length=(-2.1,2.3),ridge=(-1.9,2.),
            soften=(0.,1.),rise=(-1.35,1.45),spacing=(-1.,1.),floor=(-1.4,1.4))


def lining_weights(p,tri,lip,wall):
    """Distance along the surface does not leak across a close pair of rims."""
    a,b=tri.ravel(),np.roll(tri,-1,axis=1).ravel()
    pairs=np.unique(np.stack([np.minimum(a,b),np.maximum(a,b)],1),axis=0)
    i,j=pairs.T
    dist=np.linalg.norm(p[i]-p[j],axis=1)
    graph=coo_matrix((dist,(i,j)),shape=(len(p),len(p))).tocsr()
    def distance(indices):
        return dijkstra(graph,directed=False,indices=indices.ravel(),min_only=True)
    inside,outside=distance(wall),distance(lip)
    # A wall seed is roughly six mm beyond the lip. Identify the visible
    # inner half of the lip bevel on both the dense and coarse charts.
    near=np.isfinite(inside)&np.isfinite(outside)
    weight=np.zeros(len(p))
    weight[near]=smooth(5.15,2.8,inside[near]-outside[near])*smooth(8.1,5.8,inside[near])
    return weight


def ribbon(p,points,radii):
    t=np.linspace(0,1,len(points))
    s=np.linspace(0,1,96)
    curve=CubicSpline(t,points,bc_type="natural")(s)
    distance,idx=cKDTree(curve).query(p)
    return np.exp(-(distance/np.interp(s[idx],t,radii))**2),curve


class Anatomy(Chart):
    def __init__(self,folder,key,previous):
        super().__init__(folder,key,control_root=previous)
        self.interior=lining_weights(self.p,self.tri,self.indices["lip"],self.indices["wall"])
        self.axes=self.build_rig()

    def build_rig(self):
        p=self.p
        x,y,z=p.T
        a=abs(x)
        folded=np.c_[a,y,z]
        def vec(dx=0.,dy=0.,dz=0.):
            return np.stack(np.broadcast_arrays(np.sign(x)*dx,dy,dz),1)
        def bell(cx,cy,cz,w,h,d):
            return np.exp(-((a-cx)/w)**2-((y-cy)/h)**2-((z-cz)/d)**2)
        # Infer the local guide geometry from each side of the actual free
        # edge, never from fixed parameter index offsets in screen space.
        shell=p[self.indices["outer"]].copy()
        shell[:,:,0]=abs(shell[:,:,0])
        q=shell.mean(0)
        r=q.mean(0)
        medial,dome,lateral,sill=[None]*4
        medial,self.medial=ribbon(folded,[[1.9,q[4,1]-1.,q[4,2]],q[3]+[-2.,.2,0.],
                    q[1]+[-3.1,.1,1.],[2.3,-3.4,-2.],[2.9,-1.,-.5]],[3.,2.8,3.,4.,4.5])
        lateral,self.lateral=ribbon(folded,[[3.2,-1.,-.6],q[0]+[-.5,2.8,2.],
                    q[10]+[0.,2.9,1.1],q[9]+[1.4,2.4,0.],q[8]+[1.7,1.9,-.7]],
                    [4.7,4.8,4.2,4.2,4.6])
        sill,self.sill=ribbon(folded,[q[3],q[4]+[0.,-.9,-.3],q[5]+[0.,-.9,-.6],
                    q[6]+[0.,-1.2,-.5],q[7]+[.9,-.5,0.]],[2.,2.6,2.6,2.9,3.])
        dome=bell(3.4,-1.1,-1.8,5.5,5.6,5.4)
        tip=bell(0.,-1.1,-2.,7.7,7.8,7.2)
        col=bell(0.,-6.8,-8.,3.6,4.7,7.6)
        foot=bell(q[8,0]+.5,q[7,1],q[7,2]+1.,4.7,4.5,5.4)
        fold=bell(q[8,0]+3.8,-5.8,q[7,2]-2.9,2.2,5.,4.6)
        low=bell(q[7,0]+1.4,q[7,1]-2.65,q[7,2]-1.85,4.,1.9,3.7)
        wall=bell(q[8,0]-1.6,q[9,1]+.7,q[9,2],4.65,3.2,4.2)
        dx,dy,dz=(folded-r).T
        radius=np.sqrt((dx+.36*dz)**2+dz**2)
        ring=smooth(.2,2.2,radius)*smooth(8.8,5.8,radius)*smooth(5.3,2.4,abs(dy-.35*dz))*smooth(.9,3.8,a)
        front=smooth(-1.4,3.2,dz)
        outer=smooth(-.9,3.,dx)
        ridge=bell(0.,11.,-4.7,6.,8.6,7.8)
        # Outer and inner loops move in opposite directions when the
        # thickness control is varied, without closing the entire nostril.
        lo,li=self.indices["outer"][:,7:11],self.indices["lip"][:,7:11]
        normal=p[lo]-p[li]
        normal/=np.maximum(.1,np.linalg.norm(normal,axis=-1,keepdims=True))
        support=np.zeros_like(p)
        support[lo],support[li]=normal,-normal
        pins=np.linalg.norm(support,axis=1)>0.
        for _ in range(25):
            support=np.where(pins[:,None],support,self.average@support)
        fields=dict(
            medial=vec(.30*medial,-.34*medial,.54*medial),
            lateral=vec(.14*lateral,.75*wall-.16*foot,.47*lateral-.28*wall),
            dome=vec(.5*dome,-.26*dome,.96*dome-.69*tip),
            flare=vec(.88*foot+.40*wall,-.17*foot,.23*foot),
            crease=vec(-.12*fold,.22*low,-.79*fold-.74*low),
            sill=vec(.02*sill,-.33*sill,.77*sill-.34*low),
            brace=.23*support+vec(.09*foot,-.14*foot,.16*foot),
            aperture=vec(dx*ring,.58*dy*ring,dz*ring),
            taper=vec(-.85*front*ring*dx/4.,-.18*outer*front*ring,.19*front*ring),
            oblique=vec(-.23*dz*ring,.26*dx*ring,-.15*dx*ring),
            pitch=vec(0.,.22*dz*ring,.04*dy*ring),
            keel=vec(.23*col,-.54*col,.87*col),
            lobule=vec(.04*foot,-.59*foot,1.15*foot+.19*lateral-.53*low),
            hook=vec(0.,-.94*tip-.34*col,.10*tip),
            length=vec(0.,0.,tip-.15*col),ridge=vec(0.,0.,ridge),
            rise=vec(0.,ring*front-.29*wall,.13*front*ring),
            floor=vec(0.,ring*(1.-front),-.21*sill),
            spacing=vec(ring))
        L=self.L
        B=L.T@L
        # A displacement smoothness term alone preserves sharp bends in
        # the inherited mesh. Include a bounded relaxation of the free edge.
        level=.95+5.*(1.-self.locked)
        high=len(p)>15000
        lhs=diags(level)+(2.8 if high else .65)*B+(5. if high else .44)*B.T@B
        columns=np.column_stack(list(fields.values()))
        result=spsolve(lhs.tocsc(),level[:,None]*columns)
        axes={k:result[:,i*3:i*3+3]*self.locked[:,None] for i,k in enumerate(fields)}
        cap=smooth(1.,3.,a)*smooth(21.,16.,a)*smooth(2.,-3.,y)*smooth(-15.,-10.,y)
        damp=cap*self.locked*smooth(-21.,-17.,z)
        q=p.copy()
        for _ in range(21 if high else 8):
            q+=.38*damp[:,None]*(self.average@q-q)
        axes["soften"]=q-p
        require(set(axes)==set(LIMITS),"Incomplete subunit chart")
        return axes

    def offset(self,c):
        require(set(c)<=set(LIMITS),"Unknown nasal subunit")
        for k,v in c.items():
            require(type(v) in (int,float) and LIMITS[k][0]<=v<=LIMITS[k][1],"Out of bounds "+k)
        delta=sum((self.axes[k]*c.get(k,0.) for k in LIMITS),np.zeros_like(self.p))
        require(np.max(np.linalg.norm(delta,axis=1))<4.25,"Excessive compound motion")
        return delta

    def glb(self,c,optics):
        delta=self.offset(c)
        blob=self.write_delta(delta,CREDIT)
        return portrait(self,delta,blob,optics) if optics is not None else blob

    def stats(self,c,views=("profile",)):
        q=self.p+self.offset(c)
        rim,lip,wall=[q[self.indices[k]] for k in ("outer","lip","wall")]
        widths=np.linalg.norm(rim-lip,axis=2)[:,7:11]
        # Adjacent cells on the ring must keep their local order.
        normal=np.cross(np.roll(lip,-1,axis=1)-lip,wall-lip)
        base=self.p[self.indices["lip"]]
        rest=np.cross(np.roll(base,-1,axis=1)-base,self.p[self.indices["wall"]]-base)
        require(np.all((normal*rest).sum(-1)>0),"Aperture cage reversed")
        return dict(mean_edge_mm=float(widths.mean()),min_edge_mm=float(widths.min()),
                    sill_width_mm=float(np.linalg.norm(rim[1,4]-rim[1,7])),
                    separation_mm=float(lip[1,:,0].min()-lip[0,:,0].max()),
                    peak_mm=float(np.linalg.norm(q-self.p,axis=1).max()),
                    projected={v:paths(q+self.tip,self.tri,self.interior,a,e) for v,a,e in MACRO if v in views})

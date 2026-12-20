"""Opt-in HM08 nasal patch. The stored HM08 cage and all existing control IDs stay intact."""
from functools import cache
from numbers import Real
from math import isfinite
import numpy as np
from scipy.spatial import cKDTree
from surface import hm08, smooth, neighbours, normalize, normals

# A full circuit around the positive-X aperture, starting at the anterior rim.
OUT = np.array([7043,7064,7068,7072,7076,7054,7095,7055,7088,7085,7084,7124])
LIP = np.array([7089,7090,7091,7092,7093,7094,7096,7082,7087,7086,7083,7125])
WALL = np.array([7109,7110,7111,7112,7113,7114,7115,7105,7108,7107,7106,7126])
INNER = np.array([7145,7146,7147,7148,7149,7150,7151,7141,7144,7143,7142,7152])
CAP = np.arange(7153,7159)
# Engineering bounds in local millimetres, except for the explicitly named ratios.
LIMITS = dict(spacing=(8.,10.6), half_width=(3.3,4.9), half_length=(3.5,5.2),
              shear_ratio=(.05,.49), pitch_ratio=(.24,.62), vault=(0.,1.2),
              rim_height=(-3.1,-1.3), rim_radius=(.6,1.3), depth=(4.,8.5),
              throat_ratio=(.42,.81), tip_projection=(-.3,2.), tip_rise=(-1.,1.2),
              tip_fullness=(-.4,1.1), paired_dome=(0.,.6), bridge=(-.9,.6),
              sidewall=(-.7,.5), wing_width=(-.9,1.2), wing_fullness=(0.,1.9),
              wing_drop=(.2,2.7), groove=(0.,1.6), sill=(0.,1.4),
              column_drop=(-.7,1.2), column_width=(-.55,.45), subnasale=(-1.8,.6))


def validate(c):
    if set(c)!=set(LIMITS):
        raise ValueError("Missing or extra nose control")
    for k,(lo,hi) in LIMITS.items():
        x=c[k]
        if not isinstance(x,Real) or isinstance(x,bool) or not isfinite(x) or not lo<=x<=hi:
            raise ValueError("Invalid nose control: "+k)
    if c["spacing"]-c["half_width"]-c["rim_radius"]<2.25:
        raise ValueError("Apertures too close together")


@cache
def mirror():
    base=hm08()[0]
    dist,ids=cKDTree(base).query(base*[-1,1,1])
    for group in [OUT,LIP,WALL,INNER,CAP]:
        if dist[group].max()>1e-6 or not np.array_equal(ids[ids[group]],group):
            raise ValueError("Unexpected HM08 nasal correspondence")
    return ids


def surround(v, c):
    """Independent exterior relief, compactly supported above the upper lip."""
    x,y,z=(v-v[297]).T
    a=np.abs(x)
    region=smooth(30,22,a)*smooth(-14,-8,y)*smooth(34,20,y)*smooth(-25,-17,z)
    def g(cx,cy,wx,wy):
        return np.exp(-((a-cx)/wx)**2-((y-cy)/wy)**2)*region
    side=np.sign(x)
    tip=g(0,3,7.7,8.8)
    wing=g(15,1,4.8,5.2)
    arch=g(0,16,5.1,11)
    column=g(0,-5,3.9,4.8)
    crease=g(18.2-.064*(y-1)**2,2,1.8,6)*smooth(-3,.5,y)
    delta=np.zeros_like(v)
    delta[:,0]=side*(c["wing_width"]*wing+c["tip_fullness"]*g(5,2,4,6)
                      +c["column_width"]*g(3,-5,2.5,3.8))
    delta[:,1]=c["tip_rise"]*tip-c["column_drop"]*column-c["wing_drop"]*g(15,-2,4,3.7)
    delta[:,2]=(c["tip_projection"]*tip+c["paired_dome"]*g(3.5,3,2.6,3.7)
                +c["bridge"]*arch+c["sidewall"]*g(9,11,4,8)
                +c["wing_fullness"]*wing-c["groove"]*crease
                +c["subnasale"]*g(0,-9.5,6.5,3.)+c["sill"]*g(12,-5,4,2.8))
    return delta,crease


def rings(c,scale):
    """Rounded margin, bevel, sill, vestibule and taper in an oblique local plane."""
    theta=np.arange(12)*(np.pi/6)
    u,w=-np.sin(theta),np.cos(theta)
    rx,rz=c["half_width"],c["half_length"]
    x=rx*(u*(1.-.10*w)-c["shear_ratio"]*w)
    z=rz*w
    y=c["pitch_ratio"]*z-c["vault"]*u*u+.32*u
    r=c["rim_radius"]
    centre=np.array([c["spacing"],c["rim_height"],-10.1*scale])
    def ring(k,d,bevel):
        return centre+np.column_stack([k*x,d+k*y+bevel,-.39*d+k*z])
    # Lift the lateral ends of the posterior sill. A straight cylinder
    # projects as a slit in front and an artificial circle from below.
    y+=.74*c["sill"]*(1.-w)*u*u+.76*np.maximum(0.,u)**2
    outside=ring(1+.86*r/rx,0.,.02)
    outside[:,1]-=.10*c["wing_drop"]*np.maximum(0.,u)
    rim=ring(1.,0.,0.)
    wall=c["throat_ratio"]
    depth=c["depth"]
    shoulder=ring(1+.44*r/rx,0.,-.13)
    layers=[rim,ring(1-.12*r/rx,.39,0.),ring(1-.17*r/rx,.94,0.),
            ring(.98,depth*.33,0.),ring((1.+wall)*.5,depth*.58,0.)]
    return outside,shoulder,layers,ring(wall,depth*.82,0.),ring(wall*.77,depth,0.)


def closed(f,n):
    """A closed, consistently wound welded surface has every directed edge exactly once."""
    a=f.ravel().astype(np.int64)
    b=np.roll(f,-1,axis=1).ravel().astype(np.int64)
    edges=np.sort(a*n+b)
    if (a.min()!=0 or a.max()!=n-1 or np.any(a==b) or len(np.unique(a))!=n
            or np.any(np.diff(edges)==0) or not np.array_equal(edges,np.sort(b*n+a))):
        raise ValueError("Open, flipped or non-manifold patch")


def patch(data,f,uv,c):
    """Add five support loops per side and retain the old closed quad cap and UV island."""
    validate(c)
    # Additional attribute carries continuous self-occlusion through both
    # subdivision passes. It is consumed before garment and mouth inserts.
    data=np.column_stack([data,np.zeros(len(data))])
    v=data[:,:3]*1000.
    old=v.copy()
    tip=v[297].copy()
    scale=abs(v[7054,0])/9.3
    if not .83<scale<1.25:
        raise ValueError("Nose requires a registered adult study mesh")
    delta,crease=surround(v,c)
    v+=delta
    data[:,6:9]*=(1.-.20*crease)[:,None]
    before=data[:,3:6]-data[:,:3]
    new_rows=[]
    extra_faces=[]
    extra_uv=[]
    remove=np.zeros(len(f),bool)
    for sign,ids in [(1,np.arange(len(v))),(-1,mirror())]:
        o,r,w,i,b=[ids[g] for g in [OUT,LIP,WALL,INNER,CAP]]
        outside,shoulder,layers,wall,inner=rings(c,scale)
        xyz=lambda q:tip+q*[sign,1,1]
        # Keep a distinct strip on each side of the columella. A deep
        # replacement aperture otherwise folds over the old medial sill.
        for j,k in enumerate([7065,7069,7073,7077]):
            pt=v[ids[k]]
            pt[0]=sign*min(abs(pt[0]),outside[j+1,0]-.74)
            pt[1]=min(pt[1],tip[1]+outside[j+1,1]-.54)
        for j,k in enumerate([7070,7074,7078]):
            pt=v[ids[k]]
            pt[0]=sign*min(abs(pt[0]),abs(v[ids[k-5],0])-.85)
        # Round the wing back towards the cheek, deepening the crease on
        # its rear boundary rather than colouring a dark line on the front.
        for k,forward,drop in [(7099,.35,.58),(7080,.25,.48),(7119,.18,1.15),
                               (7081,.35,-.13),(7098,.48,.12),(7056,.1,-.23),
                               (7057,-.35,.95),(11669,-.8,.2),(7053,-.46,0),
                               (11685,-.72,0),(11753,-.66,0),(11750,-.3,0)]:
            v[ids[k],1]-=drop*c["wing_drop"]*.72
            v[ids[k],2]+=forward*(c["groove"] if forward<0 else c["wing_fullness"])
        data[ids[[11669,11685,11753,7057,11750]],6:9]*=1.-.25*c["groove"]
        data[ids[[7119,7120,7121,7077,7073]],6:9]*=.53
        v[ids[[11751,11750]],2]-=c["groove"]*.78
        data[ids[[11751,11749]],6:9]*=.82
        v[o]=xyz(outside)
        v[r]=xyz(shoulder)
        v[w]=xyz(wall)
        v[i]=xyz(inner)
        # The six old closing points span the new floor. Harmonic extension keeps
        # their cyclic winding and avoids a pinched pole at the back of the recess.
        lap=neighbours(f,len(data))
        rhs=lap[b][:,i]@v[i]
        v[b]=np.linalg.solve(np.eye(len(b))-lap[b][:,b].toarray(),rhs)
        v[b,1]+=.29
        data[o,6:9]*=.83
        data[np.r_[w,i,b],6:9]*=.038
        data[np.r_[w,i,b],-1]=.79
        sel=(np.isin(f,r).sum(1)==2)&(np.isin(f,w).sum(1)==2)
        if sel.sum()!=len(r):
            raise ValueError("Unexpected old rim incidence")
        remove|=sel
        # Each old quad's exterior and interior boundary edges give the
        # winding and UVs of its replacement strips, including the reflected side.
        quads=f[sel]
        j=np.argmax(np.isin(quads,r)&np.isin(np.roll(quads,-1,axis=1),r),axis=1)
        order=(j[:,None]+np.arange(4))%4
        band=np.take_along_axis(quads,order,axis=1)
        tex=np.take_along_axis(uv[sel],order[:,:,None],axis=1)
        index=np.zeros(len(data),int)
        index[r]=np.arange(len(r))
        ix=index[band[:,:2]]
        if not np.array_equal(w[ix],band[:,3:1:-1]):
            raise ValueError("Mismatched rim loops")
        data[r,6:9]=data[o,6:9]*.59
        left,lt=band[:,:2],tex[:,:2]
        for k in range(len(layers)+1):
            u=(k+1)/(len(layers)+1)
            if k<len(layers):
                new=data[r]*(1-u)+data[w]*u
                new[:,:3]=xyz(layers[k])*.001
                new[:,3:6]=new[:,:3]+before[r]*(1-u)+before[w]*u
                new[:,6:9]=data[o,6:9]*[.32,.172,.112,.075,.047][k]
                new[:,-1]=[.15,.58,.79,.83,.87][k]
                right=len(data)+len(new_rows)*len(r)+ix
                new_rows.append(new)
            else:
                right=band[:,3:1:-1]
            rt=tex[:,:2]*(1-u)+tex[:,3:1:-1]*u
            extra_faces.append(np.hstack([left,right[:,::-1]]))
            extra_uv.append(np.concatenate([lt,rt[:,::-1]],axis=1))
            left,lt=right,rt
    data[:,:3]+=(v-old)*.001
    data[:,3:6]+=(v-old)*.001
    result=np.vstack([data,*new_rows])
    faces=np.vstack([f[~remove],*extra_faces])
    closed(faces,len(result))
    return result,faces,np.vstack([uv[~remove],*extra_uv])


def local_detail(rows,tri):
    """One local Loop pass with conforming green triangles at the boundary.

    This runs on the split render stream, before clothing or eye inserts.
    All selected edges must have two incident triangles in one UV chart.
    Only edges with both endpoints selected are split. A triangle therefore
    has exactly zero, one or three new edge points.
    """
    x,y,z=(rows[:,19:22]*1000.).T
    field=smooth(24.,18.,abs(x))*smooth(1619.,1624.,y)*smooth(1659.,1646.,y)*smooth(77.,81.,z)
    new,out,w=split_patch(rows,tri,field)
    core=w>0
    adj2=neighbours(out,len(new))
    for d in [0,6]:
        old=new[core,d+3:d+6]
        normal=normals(new[:,d:d+3],out)
        # Smooth the lighting gradient independently of the rim shape.
        normal=normalize(.50*normal+.50*(adj2@normal))
        new[core,d+3:d+6]=normalize(old+(normal[core]-old)*w[core,None])
        # Approximate bent normals on the recessed lining only. The free
        # hemisphere is towards the opening, not the overhanging dome.
        inside=new[:,22]>0
        normal=new[inside,d+3:d+6]
        escape=np.array([0.,-.94,.34])
        factor=new[inside,22:23]
        # Restrict bent normals to the outward hemisphere of the lining.
        bent=normal*(1-factor)+escape*factor
        bent+=normal*np.maximum(0.,.12-(bent*normal).sum(1,keepdims=True))
        new[inside,d+3:d+6]=normalize(bent)
    return new[:,:22],out


def split_patch(rows,tri,field):
    """Subdivide a local chart, retaining old indices and a conforming boundary."""
    field=field.copy()
    # The same geometric point may lie on two UV islands. Leave these
    # rows and their normals untouched, even if no selected edge straddles
    # the seam (an isolated vertex could still be moved by the Loop rule).
    _,inv,count=np.unique(rows[:,:3],axis=0,return_inverse=True,return_counts=True)
    field[count[inv.ravel()]>1]=0.
    mask=field>0
    n=len(rows)
    a=tri.ravel()
    b=np.roll(tri,-1,axis=1).ravel()
    other=np.roll(tri,-2,axis=1).ravel()
    use=mask[a]&mask[b]
    ids,inv,counts=np.unique(np.minimum(a[use],b[use])*n+np.maximum(a[use],b[use]),
                            return_inverse=True,return_counts=True)
    if not len(ids) or np.any(counts!=2):
        raise ValueError("The nose subdivision reached a split seam")
    inv=inv.ravel()
    edge=np.full(len(a),-1,int)
    edge[use]=n+inv
    edge=edge.reshape(-1,3)
    num=(edge>=0).sum(1)
    full,part=num==3,num==1
    if np.any(num==2):
        raise ValueError("Invalid split pattern")
    ix=(edge[part].argmax(1)[:,None]+np.arange(3))%3
    i,j,k=np.take_along_axis(tri[part],ix,axis=1).T
    h=edge[part].max(1)
    parts=[tri[num==0],np.stack([i,h,k],1),np.stack([h,j,k],1),edge[full]]
    parts.extend(np.stack([tri[full,d],edge[full,d],edge[full,d-1]],1) for d in range(3))
    out=np.vstack(parts)
    i,j=ids//n,ids%n
    mid=.5*(rows[i]+rows[j])
    across=np.zeros_like(mid)
    np.add.at(across,inv,rows[other[use]])
    mid+=(across-2*mid)*(.125*np.minimum(field[i],field[j]))[:,None]
    adj=neighbours(tri,n)
    original=rows.copy()
    original[mask]+=.375*field[mask,None]*((adj@rows)[mask]-rows[mask])
    new=np.vstack([original,mid])
    w=np.r_[field,(field[i]+field[j])*.5]
    return new,out,w

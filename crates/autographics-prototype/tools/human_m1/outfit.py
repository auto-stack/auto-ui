"""Opaque diagnostic garments, split at the hem after subdivision.
All seam copies carry the same position, normals, joint weights and morphs.
"""
import numpy as np
from scipy.sparse import coo_matrix
from scipy.sparse.csgraph import connected_components

from surface import (dressed, eye_mesh, hm08, mix, neighbours, normalize, normals,
                     refine, smooth, split)


def panel(cage, wardrobe):
    """Signed garment boundaries in the registered template, in metres."""
    x,y,z=cage.T
    x=np.abs(x)
    if wardrobe=="tracksuit":
        collar=1.465+.021*smooth(.015,.09,x)+.016*smooth(.03,-.055,z)
        collar=np.maximum(collar,1.56*smooth(.065,.11,x))
        collar+=.10*smooth(.085,.143,x)
        return np.maximum(y-collar,x-.725)
    if wardrobe=="trunks":
        return np.maximum(y-.965, .637+.012*smooth(.05,.16,x)-y)
    if wardrobe!="sport_two_piece":
        raise ValueError("Unknown review garment")
    # Full seat, mid-rise sports swim briefs. The top follows the bust and
    # underarm curves into broad straps with one uninterrupted back panel.
    bottom=np.maximum(y-.962, .804+.101*smooth(.020,.183,x)-y)
    upper=1.342+.067*smooth(.012,.101,x)-.095*smooth(.092,.171,x)
    upper-=.047*smooth(.046,-.026,z)
    body=np.maximum.reduce([y-upper, 1.193-y, x-.168])
    strap=np.maximum.reduce([np.abs(x-.094)-.020,1.294-y,y-1.50])
    return np.minimum(bottom,np.minimum(body,strap))


def cut(rows, tri, value):
    """Clip every crossing triangle and reuse edge samples on each side."""
    s=rows[:,18]-value
    inside=s<0
    flags=inside[tri]
    size=flags.sum(axis=1)
    cross=(size!=0)&(size!=3)
    if not cross.any():
        raise ValueError("No contour")
    # Rotate the exceptional corner first while retaining the source winding.
    lone=np.argmax(flags[cross]==(size[cross]==1)[:,None],axis=1)
    r=np.take_along_axis(tri[cross],(lone[:,None]+np.arange(3))%3,axis=1)
    a,b,c=r.T
    pairs=np.vstack([np.column_stack([a,b]),np.column_stack([a,c])])
    # Canonicalize the interpolation direction even when UV copies have different indices.
    pairs[~inside[pairs[:,0]]] = pairs[~inside[pairs[:,0]],::-1]
    unique,inv=np.unique(pairs,axis=0,return_inverse=True)
    i,j=unique.T
    at=(-s[i]/(s[j]-s[i]))[:,None]
    interpolated=rows[i]+at*(rows[j]-rows[i])
    interpolated[:,18]=value
    n,m=len(rows),len(unique)
    u,v=inv.reshape(2,-1)+n
    off=m*(~inside[a]).astype(int)
    au,av=u+off,v+off
    bu,bv=u+m-off,v+m-off
    new=np.vstack([tri[~cross],np.column_stack([a,au,av]),
                   np.column_stack([bu,b,c]),np.column_stack([bu,c,bv])])
    return np.vstack([rows,interpolated,interpolated]),new,n,m


def brows(rows, tri, eyes, case):
    """Sample the actual forehead triangles in projection for a raised clay brow."""
    p=rows[:,:3]
    z=eyes[:,2].mean()
    mid=eyes[:,1].mean()
    valid=(np.abs(p[:,0])<.078)&(p[:,1]>mid-.003)&(p[:,1]<mid+.048)&(p[:,2]>z-.026)
    ids=tri[valid[tri].all(axis=1)]
    a,b,c=p[ids,:2].transpose(1,0,2)
    edge=np.stack((b-a,c-a),axis=2)
    ok=np.abs(np.linalg.det(edge))>1e-11
    inv=np.linalg.inv(edge[ok])
    ids,a=ids[ok],a[ok]
    kind=case["brow"]
    width,height,arch={"arch":(.043,.0041,.0047),"gentle":(.042,.0046,.0047),
                       "broad":(.046,.0064,.004),"straight":(.044,.0058,.0038)}[kind]
    if case["age"]<18:
        width*=.88
        height*=.68
    t,v=np.meshgrid(np.linspace(0,1,90),np.linspace(-1,1,7),indexing="ij")
    base=len(rows)
    grid=np.arange(t.size).reshape(t.shape)
    q=np.stack([grid[:-1,:-1],grid[1:,:-1],grid[1:,1:],grid[:-1,1:]],axis=-1)
    q=q.reshape(-1,4)[:,[0,1,2,0,2,3]].reshape(-1,3)
    for sign,eye in zip((-1,1),eyes):
        arc=np.sin(np.pi*t**1.43)
        x=sign*(abs(eye[0])-.42*width+t*width)
        thickness=height*(.14+.86*smooth(0,.145,t))*(1.-.94*smooth(.56,1.,t))
        thickness*=1.+.080*np.sin(221*t-2.4*v)+.047*np.sin(123*t-2.8*v)
        y=eye[1]+(.0123 if kind in ("straight","broad") else .0143)+arch*arc-.0025*t+v*thickness*.5
        y+=float(case.get("brow_offset_mm",0.))*.001
        points=np.column_stack([x.ravel(),y.ravel()])
        axes=np.einsum("nij,pnj->pni",inv,points[:,None,:]-a)
        weights=np.dstack([1.-axes.sum(axis=2),axes])
        valid=weights.min(axis=2)>-1e-5
        if not np.all(valid.any(axis=1)):
            raise ValueError("Brow registration outside face")
        depths=np.einsum("pni,ni->pn",weights,p[ids,2])
        face=np.where(valid,depths,-np.inf).argmax(axis=1)
        coef=weights[np.arange(len(face)),face]
        samples=np.einsum("pi,pik->pk",coef,rows[ids[face]])
        lift=.0003+.00064*(1-v.ravel()**2)
        samples[:,2]+=lift
        samples[:,8]+=lift
        tone=.098 if case["sex"]=="female" else .071
        if case["age"]>60:
            tone+=.075
        fade=.50*smooth(.20,0,t.ravel())+.50*smooth(.76,1,t.ravel())
        grain=np.sin(241*t.ravel()+4*v.ravel())**2
        strand=tone*(1+1.62*np.abs(v.ravel())**2+2.0*fade+.69*grain)
        samples[:,12:15]=strand[:,None]
        samples[:,15]=1.
        rows=np.vstack([rows,samples])
        tri=np.vstack([tri,base+(q if sign==1 else q[:,::-1])])
        base+=len(samples)
    return rows,tri


def facial_color(p, f, local, rgb, eyes, old, recessed=False):
    n=normals(p,f)
    adj=neighbours(f,len(p))
    lap=adj@p
    shade=1.-(.05+.33*smooth(1.51,1.57,local[:,1]))*np.clip(((lap-p)*n).sum(1)/.00065,0.,1.)
    for _ in range(7):
        lap=adj@lap
    x,y,z=local.T
    upper=smooth(1.51,1.57,y)
    shade*=1.-.55*np.clip(((lap-p)*n).sum(1)/.0024,0.,1.)*upper
    # Keep the vermilion volume readable on a monochrome surface.
    ax=np.abs(x)
    bow=.0085-.0035*np.exp(-(x/.004)**2)
    width=.0013+np.where(y>1.601,bow,.0108)*np.sqrt(np.maximum(0.,1-(ax/.023)**2))
    verm=smooth(1.24,.74,np.abs(y-1.601)/width)*smooth(.0245,.019,ax)*smooth(.068,.079,z)
    shade*=1.-.47*verm
    # Occlusion follows the naris and alar rim, without extending down the philtrum.
    nose=np.exp(-((ax-.0095)/.0058)**4-((y-1.628)/.0054)**4)
    if not recessed:
        shade*=1.-.92*nose*smooth(.064,.077,z)*smooth(.096,.084,z)
    orbit=np.exp(-((ax-.031)/.024)**4-((y-1.678)/.012)**2)*smooth(.038,.063,z)
    shade*=1.-.36*orbit
    lid=np.exp(-np.square((ax-.032)/.015)**2-((y-1.677)/.00215)**2)
    shade*=1.-.36*lid*smooth(.044,.066,z)
    shade*=1.-.13*np.exp(-((ax-.009)/.005)**2-((y-1.669)/.017)**2)*smooth(.052,.068,z)
    # Restrict sculpted age cues to the eye sockets, forehead and outer cheeks.
    if old:
        ax=np.abs(p[:,0])
        dy=p[:,1]-eyes[:,1].mean()
        front=smooth(eyes[:,2].mean()-.012,eyes[:,2].mean()+.001,p[:,2])
        across=smooth(.049,.021,ax)
        for row in (.032,.039,.046):
            line=dy-row+.002*np.cos(ax*78)
            shade*=1.-.19*front*across*np.exp(-np.square(line/.0013))
        fold=ax-(.016-.32*(dy+.04))
        shade*=1.-.31*front*smooth(-.042,-.060,dy)*smooth(-.099,-.079,dy)*np.exp(-(fold/.0026)**2)
    return rgb*shade[:,None]


def oral_details(rows,tri,ctrl,mouth):
    """Small rounded upper arch and tongue behind the HM08 inner lip line."""
    # Parametric ellipsoids in latitude and longitude. Keep the two poles
    # separate from the side rings to avoid zero-area fans.
    def solid(center,radii,power,travel,albedo):
        lat,lon=np.meshgrid(np.linspace(-1.554,1.554,14),
                            np.arange(28)*(np.pi/14),indexing="ij")
        xyz=np.stack((np.cos(lat)*np.cos(lon),np.sin(lat),np.cos(lat)*np.sin(lon)),axis=-1)
        shape=np.sign(xyz)*np.abs(xyz)**power
        points=center+shape.reshape(-1,3)*radii
        normal=normalize((np.sign(xyz)*np.abs(xyz)**(2-power)).reshape(-1,3)/radii)
        if power<.9:
            points[:,2]-=21*points[:,0]**2
            normal[:,0]+=42*points[:,0]*normal[:,2]
            normal=normalize(normal)
        rgb=(albedo*(.68+.32*np.maximum(0,normal[:,2])))[:,None]*np.array([1.,.98,.946])
        idx=np.arange(lon.size).reshape(lon.shape)
        nxt=np.roll(idx,-1,axis=1)
        q=np.stack([idx[:-1],idx[1:],nxt[1:],nxt[:-1]],axis=-1)
        pts=np.column_stack([points,normal,points+travel,normal,rgb,np.ones(len(points)),
                            np.stack([lon/(2*np.pi),lat/np.pi+.5],axis=2).reshape(-1,2)])
        return pts,q.reshape(-1,4)[:,[0,1,2,0,2,3]].reshape(-1,3)
    center=ctrl[520].copy()
    width=np.linalg.norm(ctrl[435]-ctrl[7195])
    for side in (-1,1):
        for tooth in range(3):
            w=.152*width
            origin=center+np.array([side*(tooth+.5)*w,.0018+tooth*.00050,-.0056])
            pts,faces=solid(origin,[w*.496,.00495,.0024],.36,np.zeros(3),.235-.036*tooth)
            tri=np.vstack([tri,len(rows)+faces])
            rows=np.vstack([rows,pts])
    tongue=center+[0.,-.006,-.014]
    pts,faces=solid(tongue,[.30*width,.0053,.0088],1.,.64*(mouth[523]-ctrl[523]),.109)
    tri=np.vstack([tri,len(rows)+faces])
    return np.vstack([rows,pts]),tri


def build(case, ctrl, mouth, neck_w, eyes, radii, lip_loop, eye_loop):
    cage,f,uv,joint,weight=hm08()
    mode=case["wardrobe"]
    if case["age"]<18 and mode!="tracksuit":
        raise ValueError("Child review requires long athletic clothing")
    arm=np.sum(weight*(((joint>=6)&(joint<=10))|((joint>=17)&(joint<=21))|(joint>=30)),axis=1)
    # Only the garment regions inherit fabric fairing; no underlying second shell.
    base,_=dressed(ctrl,cage,f,arm)
    sdf=panel(cage,mode)
    v=ctrl.copy()
    if mode=="tracksuit":
        v=mix(v,base,smooth(.022,-.018,sdf))
        # Extra fabric ease and a gently ribbed band at the shirt and ankle.
        x,y,_=cage.T
        garment=smooth(.025,-.024,sdf)*smooth(.04,.18,y)
        ease=.006+.008*smooth(1.08,.56,y)+.008*np.exp(-((y-1.01)/.092)**2)
        ease+=.003*np.cos(y*118)*np.exp(-((y-.992)/.087)**2)
        v+=normals(ctrl,f)*(garment*ease)[:,None]
        # Fair the sweatshirt over the rib cage. Preserve sleeves, hands and collar.
        adj=neighbours(f,len(v))
        cloth=smooth(1.03,1.18,y)*smooth(1.448,1.362,y)*smooth(.035,.095,cage[:,2])
        for _ in range(18):
            v+=.55*cloth[:,None]*(adj@v-v)
        v[:,2]+=.007*cloth
        # Use a loose, smooth front panel for age comparisons.
        zone=(y>1.)&(y<1.47)&(np.abs(x)<.158)&(cage[:,2]>.048)
        xy=v[zone,:2]
        win=np.exp(-np.square((xy[:,None]-xy)/[.067,.051]).sum(2))
        win/=win.sum(1,keepdims=True)
        front=win@v[zone,2]+.011
        strength=smooth(1.075,1.191,y[zone])*smooth(1.448,1.355,y[zone])*smooth(.055,.099,cage[zone,2])
        v[zone,2]+=strength*(front-v[zone,2])
    else:
        lower=smooth(.015,-.019,sdf)*smooth(1.04,.955,cage[:,1])
        v=mix(v,base,lower)
        if mode=="sport_two_piece":
            top=smooth(.014,-.013,sdf)*smooth(1.12,1.18,cage[:,1])
            v=mix(v,base,.60*top)
            # Spread the fabric tension through nearby rows instead of tracing
            # the high-frequency details of the control cage.
            adj=neighbours(f,len(v))
            region=smooth(1.207,1.252,cage[:,1])*smooth(1.37,1.30,cage[:,1])*smooth(.06,.12,cage[:,2])
            for _ in range(20):
                v+=.50*region[:,None]*(adj@v-v)
            # A supported sport panel has a continuous profile at the centre.
            select=(region>.06)&(np.abs(cage[:,0])<.157)
            front=v[select]
            r2=np.square((front[:,None,:2]-front[None,:,:2])/[.041,.048]).sum(2)
            influence=np.exp(-r2)
            influence/=influence.sum(1,keepdims=True)
            v[select,2]+=.76*region[select]*(influence@front[:,2]-front[:,2])
    # Smooth sparse cage edges below the neck without blurring the face.
    adj=neighbours(f,len(v))
    torso=smooth(1.548,1.48,cage[:,1])*smooth(.741,.639,np.abs(cage[:,0]))*smooth(.08,.20,cage[:,1])
    for _ in range(3):
        v+=.29*torso[:,None]*(adj@v-v)
    rgb=np.tile([.43,.422,.415],(len(ctrl),1))
    adj=neighbours(f,len(cage)).tocoo()
    rim=np.isin(np.arange(len(cage)),lip_loop)
    inside=~(rim[adj.row]|rim[adj.col])
    _,labels=connected_components(coo_matrix(
        (adj.data[inside],(adj.row[inside],adj.col[inside])),shape=adj.shape))
    rgb[labels==labels[537]]*=.032
    rgb[rim]*=.23
    rgb[eye_loop]*=.38
    rgb[eye_loop[:,:14]]*=.25
    source=np.column_stack([v,v+mouth-ctrl,rgb,neck_w,cage])
    if "nasal" in case:
        from nose_topology import patch
        source,f,uv=patch(source,f,uv,case["nasal"])
    data,quads,tex=refine(source,f,uv)
    local=data[:,10:13]
    boundary=panel(local,mode)
    if mode=="sport_two_piece":
        adj=neighbours(quads,len(local))
        area=smooth(1.28,1.37,local[:,1])
        for _ in range(4):
            boundary+=.4*area*(adj@boundary-boundary)
        boundary-=.003*area
    hem=.0007*np.exp(-(boundary/.010)**2)
    offset=(.0025*smooth(.007,-.007,boundary)+hem)[:,None]*normals(data[:,:3],quads)
    a,b=data[:,:3]+offset,data[:,3:6]+offset
    colors=facial_color(a,quads,local,data[:,6:9],eyes,case["age"]>60,"nasal" in case)
    args=np.column_stack([a,normals(a,quads),b,normals(b,quads),colors,data[:,9],boundary,local,data[:,13:]])
    mesh,tex,tri=split(args,quads,tex)
    rows=np.column_stack([mesh[:,:16],tex,mesh[:,16:]])
    if "nasal" in case:
        from nose_topology import local_detail
        rows,tri=local_detail(rows,tri)
    rows,tri,n,m=cut(rows,tri,0.)
    cloth=rows[:,18]<0
    cloth[n:n+m]=True
    y=rows[:,20]
    x=np.abs(rows[:,19])
    base_tone=np.array([.049,.086,.119]) if case["sex"]=="male" else np.array([.087,.151,.183])
    if mode=="tracksuit":
        base_tone=np.array([.12,.19,.241]) if case["sex"]=="male" else np.array([.21,.172,.197])
        if case["age"]>60:
            base_tone*=.71
    tone=np.broadcast_to(base_tone,(len(rows),3)).copy()
    if mode=="tracksuit":
        tone[(y<.914)&(x<.29)]=[.062,.085,.108]
        tone[y<.105]=[.108,.116,.122]
        tone*=1.+.42*np.exp(-np.square((x-.179)/.012))[:,None]*smooth(1.07,.9,y)[:,None]
    tone*=1.-.12*np.exp(-np.square((rows[:,18]+.017)/.010))[:,None]
    rows[cloth,12:15]=tone[cloth]
    # Split a second time for a narrow light binding with a precise inside edge.
    rows,tri,n,m=cut(rows,tri,-.008)
    trim=(rows[:,18]>=-.008)&(rows[:,18]<0)
    trim[n:n+m]=False
    trim[n+m:]=True
    trim[(rows[:,18]==0)&(rows[:,12]<.24)]=True
    rows[trim,12:15]=base_tone*1.22
    if mode=="sport_two_piece":
        # Plain fabric on the narrow straps avoids a broken stripe where two
        # bindings converge near the top of the shoulder.
        shoulder=smooth(1.235,1.298,rows[:,20])*(rows[:,18]<=0)*(rows[:,12]<.24)
        rows[:,12:15]=mix(rows[:,12:15],base_tone,shoulder)
    if mode=="tracksuit":
        # The top overlaps the trousers. Cut the waist instead of interpolating across rows.
        rows[:,18]=rows[:,20]-.966
        rows,tri,n,m=cut(rows,tri,0.)
        waistband=(rows[:,20]<.966)&(rows[:,20]>.91)
        rows[waistband,12:15]=[.060,.083,.107]
        rows[n:n+m,12:15]=[.06,.083,.107]
        rows[n+m:,12:15]=base_tone*.62
    rows,tri=brows(rows,tri,eyes,case)
    rows=rows[:,:18]
    rows,tri=oral_details(rows,tri,ctrl,mouth)
    rows[:,3:6]=normalize(rows[:,3:6])
    rows[:,9:12]=normalize(rows[:,9:12])
    if mode=="tracksuit":
        from hair import geometry
        hair,norm,color,faces=geometry(case,ctrl)
        tri=np.vstack([tri,len(rows)+faces])
        rows=np.vstack([rows,np.column_stack([hair,norm,hair,norm,color,
                                               np.ones(len(hair)),(norm[:,:2]+1)*.5])])
    for center,radius in zip(eyes,radii):
        sphere,norm,color,ef=eye_mesh(center,radius)
        iris=smooth(.865,.926,norm[:,2])
        color*=((.63-.28*iris)*(1.-.62*smooth(.016,.47,norm[:,1])))[:,None]
        color+=.74*np.exp(-((norm[:,0]+.119)**2+(norm[:,1]-.116)**2)/.0022)[:,None]
        tri=np.vstack([tri,len(rows)+ef[:,[0,1,2,0,2,3]].reshape(-1,3)])
        rows=np.vstack([rows,np.column_stack([sphere,norm,sphere,norm,color,np.ones(len(sphere)),
                                               (norm[:,:2]+1)*.5])])
    return rows[:,:3],rows[:,3:6],rows[:,6:9],rows[:,9:12],rows[:,12:15],rows[:,16:18],rows[:,15].clip(0,1),tri

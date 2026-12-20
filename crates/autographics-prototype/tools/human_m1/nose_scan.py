"""Regional differential transfer from Artec Face. No texture or remote code is loaded."""
from hashlib import sha256
from pathlib import Path
from zipfile import ZipFile

import numpy as np
from scipy.optimize import least_squares
from scipy.spatial import cKDTree
from scipy.spatial.transform import Rotation
from scipy.sparse import coo_matrix, eye, diags
from scipy.sparse.linalg import spsolve

from surface import normals, normalize, smooth

ZIP_SHA="b2c7cd4e55849f85e786c5fdb74fe7f89ff135499429ec9464db21f175f275a7"
PLY_SHA="2f62f3ef598cf8eb804460666f63819186a41a8a77ae354f0aa8a812ee613615"
PAGE="https://www.artec3d.com/3d-models/face"
LICENSE="https://creativecommons.org/licenses/by/3.0/"
CREDIT=("Local nasal surface differentials adapted from Face by Artec Group inc. (Artec 3D), "
        +PAGE+", CC BY 3.0 "+LICENSE+". Changed orientation, scale, registration, local geometry "
        "and shading. No scan textures. AGE synthetic character study.")


def read_scan(archive):
    if sha256(Path(archive).read_bytes()).hexdigest()!=ZIP_SHA:
        raise ValueError("Expected the pinned Artec Face PLY archive")
    with ZipFile(archive) as src:
        buf=src.read("face_ply (1)/face.ply")
        terms=src.read("face_ply (1)/license.txt")
    if sha256(buf).hexdigest()!=PLY_SHA or b"Attribution 3.0 Unported" not in terms:
        raise ValueError("Unexpected scan source or attribution")
    offset=buf.index(b"end_header\n")+11
    p=np.frombuffer(buf,"<f4",3*150002,offset).reshape(-1,3).astype(float)
    f=np.frombuffer(buf,[("n","u1"),("idx","<i4",(3,))],300000,offset+p.size*4)
    if not np.all(f["n"]==3) or f["idx"].min()<0 or f["idx"].max()>=len(p) or not np.isfinite(p).all():
        raise ValueError("Invalid scan geometry")
    return p,f["idx"].astype(int)


def orient(p,f):
    """Estimate the midsagittal plane by robust reflected point-to-plane ICP."""
    origin=p[p[:,2].argmax()]
    rel=p-origin
    region=(abs(rel[:,0])<35)&(abs(rel[:,1])<38)&(rel[:,2]>-38)
    a=rel[region]
    n=normals(p,f)[region]
    tree=cKDTree(a)
    def axis(q):
        return np.array([np.sqrt(1.-q[0]**2-q[1]**2),q[0],q[1]])
    q=np.array([0.,.22,0.])
    for _ in range(14):
        u=axis(q)
        dist,k=tree.query(a-2*(a@u-q[2])[:,None]*u)
        keep=dist<4
        x=a[keep]
        closest=a[k[keep]]
        targets=n[k[keep]]
        def residual(w):
            direction=axis(w)
            difference=x-2*(x@direction-w[2])[:,None]*direction-closest
            return (difference*targets).sum(1)
        q=least_squares(residual,q,bounds=([-.4,-.6,-10],[.4,.6,10]),
                        loss="soft_l1",f_scale=.48).x
    right=axis(q)
    front=np.cross(right,[0,1.,0.])
    front/=np.linalg.norm(front)
    frame=np.stack([right,np.cross(front,right),front])
    oriented=(p-origin)@frame.T
    centre=oriented[oriented[:,2].argmax()].copy()
    centre[0]=q[2]
    oriented-=centre
    valid=(abs(oriented[:,0])<41)&(abs(oriented[:,1])<46)&(oriented[:,2]>-50)
    local=f[valid[f].all(1)]
    ids,inv=np.unique(local.ravel(),return_inverse=True)
    return oriented[ids],inv.reshape(-1,3),dict(origin_mm=origin.tolist(),frame=frame.tolist(),
            translation_mm=centre.tolist(),source_vertices=len(p),source_faces=len(f),
            sample_vertices=len(ids),sample_faces=len(local),archive_sha256=ZIP_SHA,
            ply_sha256=PLY_SHA,source=PAGE,license=LICENSE)


def register(points,faces,target,normal,mask,*,population=False):
    """Fit only low-order pose and three global scales. No per-vertex warping here."""
    x=target[mask]
    n=normal[mask]
    if len(x)<100:
        raise ValueError("Insufficient lateral, tip and dorsum coverage")
    # Use a uniform spatial sampling to avoid weighting the dense ring like the whole nose.
    take=np.unique(np.round(x/1.65),axis=0,return_index=True)[1]
    x,n=x[take],n[take]
    ns=normals(points,faces)
    init=np.array([.96,.97,.72,-.13,0.,0.,0.,-.3,0.])
    bounds=np.array([.18,.19,.15,.16,.05,.05,.78,1.75,1.45])
    if population:
        # Retain donor differences in aspect ratio. Prior and scale bounds
        # are identical for every scan and both recipient charts.
        init[:6]=[1.,1.,1.,0.,0.,0.]
        bounds[:6]=[.075,.075,.075,.33,.15,.12]
    def transform(q):
        return Rotation.from_rotvec(q[3:6]).as_matrix()@np.diag(q[:3])
    def forward(q):
        return points@transform(q).T+q[6:]
    def matches(q):
        dist,ids=cKDTree(forward(q)).query(x)
        m=normalize(ns[ids]@np.linalg.inv(transform(q)))
        return dist,ids,m
    q=init.copy()
    start=float(np.median(matches(q)[0]))
    for _ in range(13):
        d,indices,m=matches(q)
        valid=(d<5.5)&((m*n).sum(1)>.53)
        if valid.sum()<100:
            raise ValueError("Insufficient valid scan correspondences")
        near=points[indices[valid]]
        direction=normalize(n[valid]+m[valid])
        def residual(a):
            delta=near@transform(a).T+a[6:]-x[valid]
            return np.r_[(delta*direction).sum(1),.11*delta.ravel(),1.8*(a-init)/bounds]
        q=least_squares(residual,q,bounds=(init-bounds,init+bounds),loss="soft_l1",
                        f_scale=.85,max_nfev=35).x
    d,ids,m=matches(q)
    return forward(q),dict(position_mm=q[6:].tolist(),rotation_vector_rad=q[3:6].tolist(),
                           scale=q[:3].tolist(),anchors=len(d),median_before_mm=start,
                           median_after_mm=float(np.median(d)),p90_after_mm=float(np.percentile(d,90)))


def project(points,faces,x):
    """Closest clamped projection on a shortlist of incident scan triangles."""
    tris=points[faces]
    tree=cKDTree(tris.mean(1))
    if not len(tris):
        raise ValueError("No scan triangles")
    _,candidates=tree.query(x,k=list(range(1,min(12,len(tris))+1)))
    ts=tris[candidates]
    a,b,c=ts.transpose(2,0,1,3)
    n=normalize(np.cross(b-a,c-a).reshape(-1,3)).reshape(a.shape)
    def dot(r,s):
        return np.sum(r*s,axis=-1)
    p=x[:,None,:]
    shadow=p-dot(p-a,n)[:,:,None]*n
    best=np.full(n.shape[:2],np.inf)
    dest=np.zeros_like(n)
    valid=dot(n,n)>.5
    for start,end in [(a,b),(b,c),(c,a)]:
        edge=end-start
        valid&=dot(np.cross(edge,shadow-start),n)>=-1.e-9
        u=np.clip(dot(p-start,edge)/np.maximum(dot(edge,edge),1.e-14),0,1)
        q=start+u[:,:,None]*edge
        d=dot(q-p,q-p)
        dest=np.where((d<best)[:,:,None],q,dest)
        best=np.minimum(best,d)
    dest=np.where(valid[:,:,None],shadow,dest)
    ii=np.arange(len(x))
    j=dot(dest-p,dest-p).argmin(1)
    ids=candidates[ii,j]
    return dest[ii,j],n[ii,j],ids


def laplacian(p,tri):
    a,b=tri.ravel(),np.roll(tri,-1,axis=1).ravel()
    w=1./np.maximum(.20,np.linalg.norm(p[a]-p[b],axis=1))
    adj=coo_matrix((w,(a,b)),shape=(len(p),len(p))).tocsr()
    adj=adj+adj.T
    return (eye(len(p))-diags(1./np.maximum(1.e-10,adj@np.ones(len(p))))@adj).tocsr()


def field(source,p,tri,n,exterior):
    """Project the source on the registered chart and transfer band-limited relief.

    Displacement is a scalar along the recipient normal. L and L^T L denote
    membrane and bending penalties in the recipient topology. Closed walls and
    chart boundaries remain pinned. Arguments are in mm relative to each tip.
    """
    scan,faces,source_info=source
    registered,pose=register(scan,faces,p,n,exterior>.38)
    observed,ns,ids=project(registered,faces,p)
    diff=observed-p
    distance=np.linalg.norm(diff,axis=1)
    agree=(n*ns).sum(1)
    trust=exterior*smooth(4.6,1.4,distance)*smooth(.25,.73,agree)
    if (trust>.15).sum()<200:
        raise ValueError("Too few visible scan correspondences")
    L=laplacian(p,tri)
    B=L.T@L
    w=diags(trust)
    target=np.clip((diff*n).sum(1),-3.2,3.2)
    # Two regularized surfaces separate the donor's broad proportions
    # from its finer local relief. No extrapolation across the aperture.
    def fit(tension,bend):
        return spsolve(w+diags(.035+2.*(1-exterior))+tension*L.T@w@L+bend*(B.T@B),
                       trust*target)
    shape=fit(.42,1.25)
    broad=fit(45.,450.)
    detail=shape-broad
    desired=L@detail
    # Integrate donor curvature in the receiving mesh with a soft position prior.
    restore=spsolve(eye(len(p),format="csr")+.65*B+1.85*(L.T@w@L),
                     shape*.42+.78*detail+1.85*(L.T@(trust*desired)))
    result=exterior*1.65*np.tanh(restore/1.65)
    active=trust>.15
    def rms(q):
        return float(np.sqrt(np.mean(q[active]**2)))
    meta=dict(scan=source_info,registration=pose,valid_points=int(active.sum()),
              different_faces=int(len(np.unique(ids[active]))),active_region=int((exterior>0).sum()),
              projected_rms_mm=rms(target),low_rms_mm=rms(broad),relief_rms_mm=rms(detail),
              transferred_rms_mm=rms(result),max_mm=float(np.max(np.abs(result))),
              projection_error_after_rms_mm=rms(target-result),
              differential_residual_mm=rms((L@result)-desired))
    return result[:,None]*n,meta

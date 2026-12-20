"""Registered Anny measurements on FLAME 2023 Open geometry.
No FLAME PCA identity basis is inferred. All landmarks are pinned to open-probes.npz.
"""
import numpy as np
from scipy.sparse import coo_matrix
from scipy.interpolate import PchipInterpolator

from surface import hm08, dressed, smooth, normalize, normals, refine


def boundary(tris, n):
    a, b = tris.ravel(), np.roll(tris, -1, axis=1).ravel()
    key = np.minimum(a,b)*n+np.maximum(a,b)
    _, ix, count = np.unique(key, return_index=True, return_counts=True)
    if count.max() != 2:
        raise ValueError("Non-manifold source")
    edges = ix[count==1]
    lookup = dict(zip(a[edges].tolist(), b[edges].tolist()))
    if len(lookup)!=len(edges):
        raise ValueError("Open or branched edge chain")
    loops=[]
    while lookup:
        p = next(iter(lookup))
        loop = [p]
        while (q:=lookup.pop(loop[-1])) != p:
            loop.append(q)
        loops.append(np.asarray(loop))
    return loops


def weld(a, b, v):
    """Zipper loop edges in perimeter order without inserting unbound vertices."""
    b = b[::-1]
    b = np.roll(b, -np.argmin(np.linalg.norm(v[b] - v[a[0]],axis=1)))
    def knots(r):
        p = v[r]
        length = np.linalg.norm(np.roll(p, -1, axis=0)-p,axis=1).cumsum()
        return np.r_[0, length/length[-1]]
    x, y = knots(a), knots(b)
    i = j = 0
    bridge = []
    while i < len(a) or j < len(b):
        cur, top = a[i%len(a)], b[j%len(b)]
        if j==len(b) or (i < len(a) and x[i+1] <= y[j+1]):
            bridge.append([a[(i+1)%len(a)],cur,top])
            i += 1
        else:
            bridge.append([top,b[(j+1)%len(b)],cur])
            j += 1
    return np.array(bridge)


def subdivision(data, tri, uv):
    # One manifold Loop subdivision. Retain a logical surface until normal computation.
    n = len(data)
    a, b, opp = (np.roll(tri, -k, axis=1).ravel() for k in range(3))
    code = np.minimum(a,b)*n+np.maximum(a,b)
    keys, inv, counts = np.unique(code, return_inverse=True, return_counts=True)
    if not np.all(counts==2):
        raise ValueError("Missing joint, mouth or eye faces")
    inv=inv.ravel()
    mid = np.zeros((len(keys),data.shape[1]))
    np.add.at(mid,inv,data[opp])
    mid = (3.*(data[keys//n]+data[keys%n])+mid)*.125
    deg = np.bincount(a, minlength=n)
    weight = np.where(deg==3,.5625,.375)
    adj = coo_matrix((1./deg[a], (a,b)), shape=(n,n)).tocsr()
    old = data+(adj@data-data)*weight[:,None]
    ids = n+inv.reshape(tri.shape)
    tex = (uv+np.roll(uv,-1,axis=1))*.5
    def children(parent, half):
        return np.concatenate([np.stack([parent[:,i], half[:,i],half[:,i-1]],axis=1)
                               for i in range(3)]+[half])
    return np.vstack([old,mid]), children(tri,ids), children(uv,tex)


def registration(head, probes):
    """Only consult fitted control points. No external or withheld target values."""
    target = head["v"]
    ref = probes["v"]
    eye = probes["eyes"].mean(0)
    mid = head["eyes"].mean(0)
    # Two skull dimensions, pupil spacing and lower face anchor from fitted HM08.
    crown = target[:,1].max()
    y = PchipInterpolator([ref[3442,1],ref[3556,1],eye[1],ref[:,1].max()],
                          [target[[747,780,991,783],1].min(), target[5072,1],
                           mid[1], crown])
    scale_y = y(ref[:,1])
    # Linear extrapolation for the neck only.
    below = ref[:,1]<ref[3442,1]
    scale_y[below] = y(ref[3442,1]) + (ref[below,1]-ref[3442,1])
    tz = target[297,2]
    # Align the sockets, then match chin projection at the mandibular landmark.
    axial = .90 * (ref[:,2]-eye[2]) + mid[2]
    bridge = np.exp(-np.square(ref[:,0]/.023)-np.square((ref[:,1]+.010)/.034))
    axial += bridge*(tz-axial[3564])
    lower = np.exp(-np.square((ref[:,1]+.075)/.030))*smooth(-.026,.045,ref[:,2])
    axial += lower*(target[5225,2]-axial[3401])
    # Posterior skull alignment uses the neutral donor head, not survey holdouts.
    posterior = target[(target[:,1] > crown-.156),2].min()
    axial += smooth(-.03,-.151,ref[:,2])*(posterior-axial[ref[:,2].argmin()])
    scale_x = np.ptp(target[target[:,1]>crown-.082,0])/np.ptp(ref[ref[:,1]>.05,0])
    eye_scale = np.ptp(head["eyes"][:,0])/np.ptp(probes["eyes"][:,0])
    orbit = smooth(-.022,.012,ref[:,1])*smooth(.064,.04,ref[:,1])*smooth(-.019,.012,ref[:,2])
    scale = scale_x+(eye_scale-scale_x)*orbit
    nose_w = np.ptp(target[[5056,337,284,340,11673,7099,7053,7102],0])
    tip = np.exp(-np.square(ref[:,0]/.030)-np.square((ref[:,1]+.014)/.014))*smooth(.026,.051,ref[:,2])
    scale += tip*(nose_w/np.ptp(ref[[1609,2745],0])-scale[1609])/tip[1609]
    x = (ref[:,0]-eye[0])*scale
    return np.column_stack([x,scale_y,axial])


def open_geometry(head, probes):
    ref = probes["v"]
    if ref.shape != (5023,3) or probes["faces"].shape!=(9976,3):
        raise ValueError("Unexpected Open model topology")
    base = registration(head,probes)
    # Keep authored articulation separate from the rest fit.
    actions = np.column_stack([probes[k]-ref for k in ("mouth","emotion","gaze")])
    col = np.tile([.50,.475,.44],(len(ref),1))
    # Procedural iris values carried through ocular rotation.
    for a,b,eye in [(3931,4477,probes["eyes"][1]), (4477,5023,probes["eyes"][0])]:
        d = normalize(ref[a:b]-eye)
        radius = np.hypot(d[:,0],d[:,1])
        value = np.interp(radius,[0.,.15,.25,.405,.438,.495,1],[.008,.008,.09,.062,.035,.50,.55])
        value += .40*np.exp(-((d[:,0]+.125)**2+(d[:,1]-.11)**2)/.008)
        col[a:b] = value[:,None]*np.array([1.,.995,.985])
    # Close only the interior oral boundary. No teeth or textures from the demo.
    f = probes["faces"].astype(int)
    front = -.109 + .049*smooth(0.,-.119,ref[:,2])
    f = f[(ref[:,1]-front)[f].mean(1)>0]
    loops = sorted(boundary(f,len(base)),key=lambda r:base[r,1].mean())
    if len(loops)!=2:
        raise ValueError("Unexpected face openings")
    neck, lip = loops
    col[lip] *= .045
    lip_cap = np.stack([np.roll(lip,-1),lip,np.full(len(lip),len(base))],axis=1)
    cap = base[lip].mean(0)-np.array([0.,0.,.014])
    base=np.vstack([base,cap])
    actions=np.vstack([actions,actions[lip].mean(0)])
    col=np.vstack([col,[.018,.015,.013]])
    f=np.vstack([f,lip_cap])
    # Cylindrical diagnostic UV on the new head, unwrap only crossing corners.
    rel = base - base[3401]+[0.,.045,.085]
    tex = np.stack([.5+np.arctan2(rel[:,0],rel[:,2])/(2*np.pi),.5-rel[:,1]*3],axis=1)[f]
    patch=np.ptp(tex[:,:,0],axis=1)>.5
    tex[patch,:,0] += (tex[patch,:,0]<.5)
    return base,actions,col,f,tex,neck


def hybrid(body, head, probes):
    """Transfer the original rigged head surface onto an intact A-pose torso."""
    cage, f, uv, j, w = hm08()
    if not np.array_equal(body["faces"],f):
        raise ValueError("M1 requires registered body indices")
    v=body["v"].astype(float)
    arms = np.sum(w * (((j>=6)&(j<=10)) | ((j>=17)&(j<=21)) | (j>=30)),axis=1)
    p,col=dressed(v,cage,f,arms)
    # Smooth the quads first for accurate body loops and UVs.
    rows, quad, uv=refine(np.column_stack([p,col,cage]),f,uv)
    ref=rows[:,6:9]
    keep = (ref[quad,1].mean(1)<1.505) | (np.abs(ref[quad,0].mean(1))>.120)
    idx = [0,1,2,0,2,3]
    f = quad[keep][:,idx].reshape(-1,3)
    uv = uv[keep][:,idx,:].reshape(-1,3,2)
    ring, = boundary(f,len(rows))
    bpos = rows[:,:3]
    center = np.median(bpos[ring], axis=0)
    hp,actions,hcol,hf,hu,neck = open_geometry(head,probes)
    # Make space for an unoccluded neck strip where the shoulders rise.
    lift = bpos[ring,1].mean()+.032-hp[neck,1].mean()
    delta = hp[neck,1]-hp[neck,1].mean()
    hp[neck,1] += lift - .55*delta
    edge = len(rows)+neck
    p = np.vstack([bpos,hp])
    seam = weld(ring,edge,p)
    triangles = np.vstack([f,hf+len(rows),seam])
    uv = np.vstack([uv,hu,np.tile([[[0,0],[1,0],[.5,1]]],(len(seam),1,1))])
    # Smooth the joined strip with a fixed outer boundary.
    a,b=triangles.ravel(),np.roll(triangles,-1,axis=1).ravel()
    adj = coo_matrix((1./np.bincount(a)[a], (a,b)), shape=(len(p),len(p))).tocsr()
    band=np.zeros(len(p))
    band[np.r_[ring,edge]]=1.
    for _ in range(3):
        band=np.maximum(band,adj@band)
    for _ in range(6):
        p += .53*band[:,None]*(adj@p-p)
    pos, ai = np.unique(triangles,return_inverse=True)
    tri=ai.reshape(triangles.shape)
    all_color=np.vstack([rows[:,3:6],hcol])
    for _ in range(3):
        all_color+=band[:,None]*(adj@all_color-all_color)
    coeff=smooth(center[1]-.023,center[1]+.074,p[:,1])
    coeff[len(rows):] = np.maximum(coeff[len(rows):],smooth(.015,.048,hp[:,2]-center[2]))
    # Smooth solely around the weighted neck, preserving the eye and mouth weights.
    coeff[:len(rows)] *= smooth(.19,.088,np.abs(bpos[:,0]))
    morph=np.vstack([np.zeros((len(rows),9)),actions])
    morph*=smooth(.0,.90,coeff)[:,None]
    stack=np.column_stack([p,morph,all_color,coeff])
    # Compact away the removed head, then subdivide the connected mesh.
    stack,t,tex=subdivision(stack[pos],tri,uv)
    body_xyz=stack[:,:3]
    n = normals(body_xyz,t)
    frames=[]
    for k in range(3):
        q=body_xyz+stack[:,3+3*k:6+3*k]
        frames.extend([q,normals(q,t)])
    # UV duplicates share geometry, weights and normals from the same logical vertex.
    keys,map_id=np.unique(np.column_stack([t.ravel(),tex.reshape(-1,2)]),axis=0,return_inverse=True)
    ix=keys[:,0].astype(int)
    uv=keys[:,1:]
    palette=stack[:,15]
    tri=map_id.reshape(t.shape)
    p0,p1=body_xyz[ix],frames[0][ix]
    model=(p0,n[ix],p1,frames[1][ix],stack[ix,12:15].clip(0,1),uv,palette[ix],tri)
    extra=[(frames[k][ix],frames[k+1][ix]) for k in (2,4)]
    info=dict(backend="anny+open-5023",neck_loop_counts=[len(ring),len(edge)],
              welded_triangles=len(t),render_rows=len(p0),welded_rows=len(body_xyz),
              joint_edges=len(seam),triangles=len(tri))
    return model,center,info,extra

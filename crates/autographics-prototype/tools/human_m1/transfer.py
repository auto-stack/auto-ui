"""Map Open head probes to the measured continuous Anny surface."""
import numpy as np
from scipy.spatial import cKDTree

from fusion import combine
from hybrid import registration
from surface import smooth, eye_mesh, neighbours


def _raw_field(head, probes):
    # Register the donor once. Include jaw sensitivity as a fourth distance
    # so two lips in contact still sample separate banks of expression points.
    m = head["v"]
    jaw = head["mouth"] - m
    d = registration(head, probes)[:3931]
    rest = probes["v"]
    open_delta = (probes["mouth"] - rest)[:3931]
    affect = (probes["emotion"] - rest)[:3931]
    region = np.flatnonzero(head["neck_blend"] > 0)
    source = np.column_stack([d, open_delta[:,1]*1.45])
    target = np.column_stack([m[region], jaw[region,1]*1.45])
    distance, indices = cKDTree(source).query(target, k=6)
    kernel = 1./(.002**2 + distance**2)**1.5
    kernel /= kernel.sum(axis=1,keepdims=True)
    neck = smooth(0, .86, head["neck_blend"])
    def project(shift):
        result = np.zeros_like(m)
        result[region] = np.einsum("ij,ijk->ik",kernel,shift[indices])
        return result*neck[:,None]
    # Retain local HM08 support where the mandible or palate is occluded.
    out = .70 * project(open_delta) + .30 * jaw
    inner = head["lip_loop"]
    out[inner] = .5*(out[inner]+jaw[inner])
    group = head["eye_loop"].ravel()
    out[group] = 0.
    # Each iris uses the measured rigid motion of the donor eye. No donor
    # vertex colors, maps or third-party attachments are transferred.
    matrices=[]
    for a in (4477,3931):
        eye = slice(a,a+546)
        r = rest[eye]
        moved = probes["gaze"][eye]
        u,_,vt = np.linalg.svd((r-r.mean(0)).T@(moved-moved.mean(0)))
        if np.linalg.det(u@vt)<.99:
            raise ValueError("Open probe reflected the eyes")
        matrices.append(u@vt)
    return m+out, m+project(affect), matrices, float(np.percentile(distance[:,0],95)*1000)


def constrained_jaw(head, opened):
    """Constrain the registered jaw-open target in head-local metres."""
    rest = head["v"]
    move = opened-rest
    lip_drop = move[520,1]-move[523,1]
    throat_z, chin_z = rest[791,2], rest[780,2]
    nose_y, lip_y = rest[5072,1], rest[520,1]
    if not np.isfinite(move).all() or chin_z <= throat_z or nose_y <= lip_y:
        raise ValueError("Invalid HM08 jaw landmarks")
    if lip_drop < 0.:
        raise ValueError("Reversed jaw-open probe")

    # The transferred hinge and native mouth shape both include rear travel.
    # Keep their vertical drop, but allow anterior glide to limit excessive
    # pullback at the front of the chin to 23% of opening. This is an M1
    # artistic constraint, not an anatomical constant. Fade out at the palate.
    retreat = -move[5225,2]
    limit = .23 * lip_drop
    if retreat > limit:
        back = np.maximum(-move[:,2], 0.)
        move[:,2] += (1. - limit/retreat) * back * smooth(.0006, .003, back)
    # Keep the upper face still. Anchor the throat and ease toward the
    # underside of the chin even on heads with different depths.
    lower = smooth(nose_y, lip_y, rest[:,1])
    forward = smooth(throat_z, chin_z, rest[:,2])
    move *= (head["neck_blend"] * lower * forward)[:,None]

    # Blend only neighboring displacements at the mouth corners. Opposing
    # lips remain separate even when their surfaces almost touch.
    corner = rest[[435,7195]]
    width = np.linalg.norm(corner[1]-corner[0])
    if width <= 0.:
        raise ValueError("Collapsed lip corners")
    dist = np.linalg.norm(rest[:,None,:]-corner[None,:,:],axis=2).min(axis=1)
    blend = .8 * smooth(.36*width, .04*width, dist)
    near = neighbours(head["faces"],len(rest))
    for _ in range(2):
        move += (near @ move-move)*blend[:,None]
    return rest+move


def field(head, probes):
    opened, expression, rotations, distance = _raw_field(head,probes)
    if head.get("legacy_jaw", False):
        return opened, expression, rotations, distance
    return constrained_jaw(head,opened), expression, rotations, distance


def transfer(body, head, probes):
    # Only pose probes come from Open. Keep the registered Anny identity.
    q, expression, rotations, distance=field(head,probes)
    params=dict(head)
    params["mouth"]=q
    surf,pivot,info=combine(body,params)
    params["mouth"]=expression
    other,_,_=combine(body,params)
    if not np.array_equal(other[-1],surf[-1]) or not np.array_equal(other[0],surf[0]):
        raise ValueError("Changing expression moved the bind surface")
    p=surf[0].copy()
    n=surf[1].copy()
    eye_count=len(eye_mesh(head["eyes"][0],head["eye_radius"][0])[0])
    for no, (rotation, eye) in enumerate(zip(rotations,head["eyes"])):
        a=len(p)-(2-no)*eye_count
        ids=slice(a,a+eye_count)
        p[ids]=(p[ids]-eye)@rotation+eye
        n[ids]=n[ids]@rotation
    if not head.get("legacy_jaw", False):
        rest = head["v"]
        info["jaw_control_mm"] = dict(
            chin_dz=float(1000*(q[5225,2]-rest[5225,2])),
            gnathion_dz=float(1000*(q[780,2]-rest[780,2])),
            lip_drop=float(1000*((q[520,1]-q[523,1])-(rest[520,1]-rest[523,1]))))
    info.update(backend="anny-0.6.2-hm08+open-transfer", registration_4d_nearest_p95_mm=distance,
                morph_delta_max_mm={name:float(1000*np.linalg.norm(x-surf[0],axis=1).max())
                                    for name,x in [("jaw",surf[2]),("expression",other[2]),("gaze",p)]})
    return surf,pivot,info,[(other[2],other[3]),(p,n)]

"""Compare head joins and measure contacts in neutral, turn and jaw probes."""
import numpy as np

from surface import hm08, normals, make_surface, smooth


def turn(v, weight, center, degrees):
    a = np.deg2rad(degrees)
    c, s = np.cos(a), np.sin(a)
    r = np.array([[c, 0, -s], [0, 1, 0], [s, 0, c]])
    return v + weight[:, None] * ((v - center) @ r - (v - center))


def bounds(a):
    return dict(min=float(np.min(a)), mean=float(np.mean(a)), max=float(np.max(a)))


def neck_diagnostics(faces, base, current, transition):
    """Compare the same neck edges in each pose, before any UV vertex split."""
    x, y = faces.ravel(), np.roll(faces, -1, axis=1).ravel()
    band = (x < y) & (transition[x] != transition[y])
    a, b = x[band], y[band]
    if not len(a):
        raise ValueError("Head and torso are disconnected")
    def lengths(p):
        return np.linalg.norm(p[a] - p[b], axis=1)
    change = np.abs(lengths(current) / np.maximum(1.e-9, lengths(base)) - 1.)
    n = normals(current, faces)
    dots = np.einsum("ij,ij->i", n[a], n[b])
    bend = np.rad2deg(np.arccos(dots.clip(-1., 1.)))
    return dict(edges=len(a), length_error_p95=float(np.percentile(change, 95)),
                length_error_max=float(change.max()), normal_step_p95_deg=float(np.percentile(bend, 95)))


def contacts(p, eyes, head):
    lid = p[head["eye_loop"]]
    rim = np.linalg.norm(lid - eyes[:, None, :], axis=2)
    return dict(lid_radial_gap_mm=bounds((rim - head["eye_radius"][:, None])*1000),
                inner_lip_distance_mm=float(np.linalg.norm(p[520]-p[523])*1000))


def combine(body, head):
    cage, faces, _, _, _ = hm08()
    if str(head["backend"]) != "anny-0.6.2-hm08":
        raise ValueError("This adapter only accepts registered HM08 head targets")
    for mesh in (body, head):
        if not np.array_equal(mesh["faces"], faces):
            raise ValueError("A head or body changed the HM08 point order")
        if mesh["v"].shape != cage.shape or not np.isfinite(mesh["v"]).all():
            raise ValueError("Invalid M1 shape")
    v = body["v"].astype(float)
    h = head["v"].astype(float)
    w = np.asarray(head["neck_blend"], float).clip(0, 1)
    if np.max(np.abs((h-v)[w == 0])) > 1.e-6:
        raise ValueError("Head edit moved unrelated body regions")
    # A split, rigid head cuts the surface between rows. A registered continuous
    # head can preserve the original closed topology, bind UVs and smooth normals.
    cut = w > .5
    rim = cut[faces].any(axis=1) & ~cut[faces].all(axis=1)
    seam = np.unique(faces[rim])
    pivot = np.median(v[seam], axis=0)
    # Spread yaw along the cervical chain. A sharp assignment at the chin
    # would also rotate the collar. Anchor facial points above the transition.
    y = h[:,1]-pivot[1]
    x = np.abs(h[:,0])
    upper = smooth(-.074,.092,y)*smooth(.165,.081,x)
    jaw = smooth(.05,.082,h[:,2]-pivot[2])*smooth(-.018,.041,y)
    neck = np.maximum(upper, np.maximum(jaw,smooth(.70,1.,w)*smooth(-.04,.05,y)))
    # Keep the full jaw rigid when turning. Bind only the intermediate neck.
    neck *= smooth(1.35,1.47,cage[:,1]) * smooth(.21,.11,np.abs(cage[:,0]))
    neck[head["eye_loop"]] = neck[head["lip_loop"]] = 1.
    if not np.allclose(neck[head["indices"]].max(), 1.):
        raise ValueError("No weighted head")
    test = {}
    for key, geom, degrees in [("neutral", h, 0), ("turn", h, 30),
                                ("combined", head["mouth"], 30), ("jaw", head["mouth"], 0)]:
        p = turn(geom, neck, pivot, degrees)
        eyes = turn(head["eyes"], np.ones(2), pivot, degrees)
        hard = turn(geom, cut, pivot, degrees)
        detached = turn(geom[seam], np.ones(len(seam)), pivot, degrees)
        test[key] = dict(
            two_piece_max_gap_mm=float(1000*np.linalg.norm(detached-v[seam], axis=1).max()),
            hard_joint=neck_diagnostics(faces, h, hard, w),
            continuous=neck_diagnostics(faces, h, p, w),
            contacts=contacts(p, eyes, head))
    build = head.get("surface_builder", make_surface)
    surface = build(h, head["mouth"], neck, head["eyes"], head["eye_radius"],
                    head["lip_loop"], head["eye_loop"])
    # UV copies must have identical geometry, vertex normals, skinning and morphs.
    p, n, opened, on, _, _, palette, _ = surface
    count = len(head["v"]) + len(faces) * 3
    _, ids, inv = np.unique(p, axis=0, return_index=True, return_inverse=True)
    inv = inv.ravel()
    errors = [np.max(np.abs(t-t[ids][inv])) for t in (p,n,opened,on,palette)]
    report = dict(backend=str(head["backend"]), uv_welded_before_split=True,
                  seam_control_count=len(seam), refined_expected_points=count,
                  coincident_max_delta=max(map(float, errors)),
                  rotation_center=pivot.tolist(), poses=test,
                  render_rows=len(p), triangles=len(surface[-1]),
                  nose_minus_chin_z_mm={name:float((q[297,2]-q[5225,2])*1000)
                     for name,q in (("legacy_hmq1",cage),("source",v),("fitted",h))})
    if max(errors)>1.e-6:
        raise ValueError("Disagreement across duplicated UV rows")
    if not np.isfinite(n).all() or np.min(np.linalg.norm(n,axis=1)) < .999:
        raise ValueError("Collapsed surface normal")
    return surface, pivot, report

"""Independent read-back of the paired AGE M1 nose review. No files are written."""
from argparse import ArgumentParser
from hashlib import sha256
import json
from pathlib import Path
import struct

import numpy as np
from PIL import Image
from scipy.spatial import cKDTree

from bake import AGE, call
from nose_views import CENTRES, SIDE, VIEWS
from verify import mesh_check, require


def _read(path):
    return json.loads(path.read_text(encoding="utf8"))


def _frames(folder, key, exe=AGE):
    out = folder/key
    recipe = _read(folder/(key+".json"))
    report = _read(out/"report.json")
    # AGE recomputes the digest of the package, including the actual GLB.
    live = call(exe, folder, "validate", key+".age3d.at")
    require(report["passed"] and live["passed"] and report["stats"]==live["stats"],
            key+" stale inspection or changed AGE package")
    require(report["size"]==live["size"]==[SIDE]*2 and report["ssaa"]==2
            and report["render_size"]==report["mask_size"]==[2*SIDE]*2, "Resolution or SSAA")
    for source in (report, recipe, live):
        require(tuple(s["name"] for s in source["shots"])==VIEWS, key+" shot order")
    images, digests, masks = {}, {}, {}
    for i, (s, js, cam) in enumerate(zip(report["shots"], recipe["shots"], live["shots"])):
        name, check = s["name"], s["inspection"]
        require(not check["failures"] and s["file"]==name+".png" and
                check["width"]==check["height"]==SIDE, name+" inspection")
        for part in ("eye", "target", "fov", "time"):
            require(np.allclose(js[part], cam[part], rtol=0, atol=2.e-6), name+" Atom camera")
        require(abs(s["time"]-cam["time"])<1.e-6 and
                abs(cam["time"]-dict(talk=1.8, openprofile=1.8, reset=4.8).get(name, 0.))<1.e-6,
                name+" pose mismatch")
        path = out/s["file"]
        with Image.open(path) as image:
            require(image.size==(SIDE, SIDE) and image.format=="PNG", name+" shot format")
            image.load()
            if name in ("face", "talk", "fullprofile", "openprofile"):
                images[name] = np.asarray(image, dtype=np.int16)[:, :, :3]
        digests[name] = sha256(path.read_bytes()).hexdigest()
        mask = f"masks/{i:03d}-00.png"
        require(s["subject_masks"]=={key: mask} and set(s["subjects"])=={key}, "Mask path")
        with Image.open(out/mask) as image:
            require(image.format=="PNG" and list(image.size)==report["mask_size"], "Mask size")
            count = int(np.count_nonzero(np.asarray(image)[:, :, 0]>128))
            require(count==s["subjects"][key] and count>0, name+" visible pixels")
        masks[name] = sha256((out/mask).read_bytes()).hexdigest()
    require(len(set(digests.values()))==len(VIEWS)-1 and digests["face"]==digests["reset"]
            and masks["face"]==masks["reset"], key+" duplicate shot or reset drift")
    motion = {}
    for a, b in (("face", "talk"), ("fullprofile", "openprofile")):
        motion[b] = int((np.abs(images[a]-images[b]).max(axis=2)>3).sum())
        require(motion[b]>0, "No visible jaw activation")
    return dict(adapter=report["adapter"], backend=report["backend"],
                frames=len(digests), masks=len(masks), ssaa=2, side_px=SIDE,
                world_sha256=live["stats"]["sha256"], motion_pixels_gt3=motion,
                exact_reset=True, png_sha256=digests, mask_sha256=masks), live["stats"]


def _glb(path, stats=None, baseline=None):
    """Read the packed float positions and actual morphs, not control cage estimates."""
    blob = path.read_bytes()
    size, = struct.unpack_from("<I", blob, 12)
    doc = json.loads(blob[20:20+size])
    raw = memoryview(blob)[28+size:]

    def read(index):
        a = doc["accessors"][index]
        view = doc["bufferViews"][a["bufferView"]]
        i = view.get("byteOffset", 0)
        return np.frombuffer(raw[i:i+view["byteLength"]],
                             {5126:"<f4", 5121:"u1", 5125:"<u4"}[a["componentType"]]).reshape(a["count"], -1)

    mesh, = doc["meshes"]
    prim, = mesh["primitives"]
    attr = {name: read(j) for name, j in prim["attributes"].items()}
    pos, weights = attr["POSITION"], attr["WEIGHTS_0"]
    tri = read(prim["indices"]).reshape(-1, 3)
    pivot = np.asarray(doc["nodes"][2]["translation"], float)
    digest = sha256(blob).hexdigest()
    # The shared stage is five instances of one 12-triangle box.
    if stats is not None:
        require(stats["skin_vertices"]==len(pos) and stats["unique_triangles"]==len(tri)+12,
                "AGE stats and GLB disagree")
    summary = mesh_check(blob, baseline if baseline else
                         dict(sha256=digest, rotation_center=pivot, triangles=len(tri), render_rows=len(pos)))
    require(np.all(attr["JOINTS_0"]==[0, 1, 0, 0]) and np.all(weights[:, 2:]==0),
            "Unexpected joint assignment")
    require([n["name"] for n in doc["nodes"]]==[path.stem, "chest", "head"]
            and doc["nodes"][1]["children"]==[2] and doc["nodes"][0]["skin"]==0,
            "Head/neck hierarchy changed")
    expected = np.tile(np.eye(4), (2, 1, 1))
    expected[1, 3, :3] = -pivot
    require(np.allclose(read(doc["skins"][0]["inverseBindMatrices"]).reshape(2,4,4),
                        expected, atol=1.e-7, rtol=0.), "Invalid bind matrices")
    anim, = doc["animations"]
    require(anim["channels"]==[dict(sampler=0, target=dict(node=2, path="rotation")),
                                dict(sampler=1, target=dict(node=0, path="weights"))],
            "Wrong animation channels")
    rotation = read(anim["samplers"][0]["output"])
    require(np.allclose(rotation[:, [0, 2]], 0.) and np.allclose(np.linalg.norm(rotation, axis=1), 1.),
            "Head rotations must be unit yaw quaternions")
    delta = np.array([read(target["POSITION"]) for target in prim["targets"]])
    lengths = np.linalg.norm(delta, axis=2)
    peaks = lengths.max(axis=1)*1000
    require(delta.shape==(3,len(pos),3) and np.all(peaks>.1), "Missing action")
    summary.update(vertices=len(pos), glb_bytes=len(blob), sha256=digest,
                   peak_mm=dict(zip(mesh["extras"]["targetNames"], peaks.tolist())),
                   pivot_m=pivot.tolist(), neck_rows=int(((weights[:,1]>0)&(weights[:,1]<1)).sum()))
    return dict(p=pos, tri=tri.astype(np.int64), w=weights, d=delta, pivot=pivot), summary


def _actions(key, mesh):
    """Evaluate the authored morph-before-skin path at the turn and combined keys."""
    p, w, pivot = mesh["p"], mesh["w"][:,1:2], mesh["pivot"]
    x, y, z = (p-CENTRES[key]).T
    jaw, expression, gaze = mesh["d"]
    lip = (abs(x)<.015)&(y<-.029)&(y>-.057)&(z>-.025)
    eye = (gaze!=0).any(axis=1)
    require(lip.any() and eye.any() and not eye[lip].any() and np.all(w[eye]==1.),
            "Missing eye or mouth region")
    lower = -float(jaw[lip,1].min())*1000
    require(lower>1. and np.abs(jaw[eye]).max()<1.e-6 and np.abs(expression[lip]).max()>.0001,
            "Mouth, expression or eye controls inactive or coupled")
    angle = np.deg2rad(30)
    c, s = np.cos(angle), np.sin(angle)
    rotate = np.array([[c,0,-s],[0,1,0],[s,0,c]])
    turn = lambda v: v+w*((v-pivot)@rotate+pivot-v)
    posed = turn(p+jaw)
    require(np.allclose(posed[w[:,0]==0], (p+jaw)[w[:,0]==0]) and
            np.allclose(posed[eye], (p[eye]-pivot)@rotate+pivot), "Head skin probe")
    mixed = (w[:,0]>0)&(w[:,0]<1)
    return dict(jaw_drop_mm=lower, gaze_rows=int(eye.sum()),
                neck_turn_peak_mm=float(1000*np.linalg.norm(turn(p)[mixed]-p[mixed],axis=1).max()),
                combined_mouth_peak_mm=float(1000*np.linalg.norm(posed[lip]-p[lip],axis=1).max()))


def _crosses(triangles):
    """Proper segment/triangle crossings; deliberately exclude coplanar contacts."""
    mid = triangles.mean(axis=1)
    radius = np.linalg.norm(triangles-mid[:, None], axis=2).max(axis=1)
    # Each pair is visited by its larger bounding sphere. A global maximum
    # radius overpopulates the candidates around the fine support loops.
    nearby = cKDTree(mid).query_ball_point(mid, 2*radius)
    i = np.repeat(np.arange(len(mid)), [len(row) for row in nearby])
    j = np.concatenate(nearby)
    unique = (radius[i]>radius[j]) | ((radius[i]==radius[j]) & (i<j))
    i,j = i[unique],j[unique]
    lo,hi = triangles.min(axis=1), triangles.max(axis=1)
    overlap = np.all((lo[i]<=hi[j]) & (lo[j]<=hi[i]), axis=1)
    a,b = triangles[i[overlap]], triangles[j[overlap]]
    # UV splits have the same positions even though their row IDs differ.
    same = (a[:, :, None]==b[:, None, :]).all(axis=3).any(axis=(1,2))
    a,b = a[~same], b[~same]

    def hit(a,b):
        dot = lambda x,y: np.einsum("ij,ij->i", x,y)
        u, v = b[:,1]-b[:,0], b[:,2]-b[:,0]
        found = np.zeros(len(a), bool)
        for k in range(3):
            edge = a[:,(k+1)%3]-a[:,k]
            q = np.cross(edge,v)
            det = dot(u,q)
            ok = np.abs(det)>1.e-18
            det = np.where(ok, det, 1.)
            t = a[:,k]-b[:,0]
            r = np.cross(t,u)
            x, y, fraction = dot(t,q)/det, dot(edge,r)/det, dot(v,r)/det
            eps = 1.e-7
            found |= ok & (x>eps) & (y>eps) & (x+y<1.-eps) & (fraction>eps) & (fraction<1.-eps)
        return found
    ids = np.column_stack((i[overlap], j[overlap]))[~same]
    return ids[hit(a,b)|hit(b,a)]


def _local(key, mesh):
    p,tri,delta = mesh["p"], mesh["tri"], mesh["d"]
    x,y,z = (p-CENTRES[key]).T
    # Central nose, strictly away from the separate orbs and mouth inserts.
    core = (abs(x)<.030) & (y>-.024) & (y<.028) & (z>-.015) & ~(delta[2]!=0).any(axis=1)
    use = core[tri].any(axis=1)
    require(use.sum()>100 and np.all(mesh["w"][core,1]==1.), "Missing or detached nasal surface")
    t = tri[use]
    _, weld = np.unique(p[t.ravel()], axis=0, return_inverse=True)
    ids = weld.ravel().reshape(-1, 3)
    a,b = ids.ravel(), np.roll(ids,-1,axis=1).ravel()
    _, inverse, counts = np.unique(np.minimum(a,b)*len(a)+np.maximum(a,b),
                                   return_inverse=True, return_counts=True)
    touched = np.unique(inverse.ravel()[core[t.ravel()] | core[np.roll(t,-1,axis=1).ravel()]])
    balance = np.bincount(inverse.ravel(), weights=np.where(a>b, 1., -1.))
    invalid = touched[(counts[touched]!=2) | (balance[touched]!=0)]
    if len(invalid):
        starts = np.flatnonzero(np.isin(inverse.ravel(), invalid))[:10]
        raise ValueError(f"{key} open or misoriented nasal edges starting at rows {t.ravel()[starts]}")
    result = dict(triangles=int(use.sum()), welded_internal_edges=len(touched), poses={})
    for name, move in (("neutral",0.), ("jaw",delta[0]), ("expression",delta[1])):
        q = (p+move)[t].astype(float)
        normal = np.cross(q[:,1]-q[:,0], q[:,2]-q[:,0])
        area = .5*np.linalg.norm(normal, axis=1)*1.e6
        if name=="neutral":
            base = normal
        flipped = int((np.sum(normal*base, axis=1)<=0).sum())
        crossing = _crosses(q)
        if len(crossing):
            ids = np.flatnonzero(use)[crossing[:10]]
            raise ValueError(f"{key} {name}: {len(crossing)} nasal triangle crossings, pairs {ids.tolist()}")
        result["poses"][name] = dict(min_area_mm2=float(area.min()), normal_reversals=flipped,
                                     proper_crossings=len(crossing))
        require(area.min()>1.e-9 and flipped==0,
                f"{key} {name}: nasal triangle collapse or reversal: {result['poses'][name]}")
    return result


def inspect_mesh(path):
    """Fast GLB-only trial gate. The full verification also checks AGE package identity."""
    path = Path(path)
    mesh, details = _glb(path)
    details["actions"] = _actions(path.stem, mesh)
    details["local"] = _local(path.stem, mesh)
    return details


def _protected(key, mesh):
    x,y,z = (mesh["p"]-CENTRES[key]).T
    outside = (abs(x)>=.036) | (abs(y)>=.045) | (z<=-.030)
    eyes = (mesh["d"][2]!=0).any(axis=1) | ((abs(x)>.014)&(y>.029)&(z>-.042))
    lips = (abs(x)<.032)&(y<-.024)&(y>-.052)&(z>-.032)
    return dict(outside=outside, eyes=eyes, lips=lips,
                neck=(mesh["w"][:,1]>0)&(mesh["w"][:,1]<1)&outside)


def _compare(key, before, after):
    require(np.array_equal(before["pivot"], after["pivot"]), "Head pivot changed")
    protection = _protected(key, before)
    changed = {}
    for src, dst in ((before, after), (after, before)):
        masks = _protected(key, src)
        dist, index = cKDTree(dst["p"]).query(src["p"])
        for region, mask in masks.items():
            require(mask.any(), "Empty comparison region "+region)
            maximum = 1000*float(dist[mask].max())
            require(maximum<.002, f"{key} {region} point drift {maximum} mm")
            ids = index[mask]
            w = float(np.abs(src["w"][mask]-dst["w"][ids]).max())
            d = float(np.linalg.norm(src["d"][:,mask]-dst["d"][:,ids],axis=2).max())*1000
            require(w<=1.e-6 and d<.002, f"{key} {region} weight/action drift {w}, {d} mm")
            row = changed.setdefault(region, dict(before_rows=int(protection[region].sum())))
            for name, val in [("position_mm",maximum), ("weight",w), ("action_mm",d)]:
                row[name] = max(val, row.get(name,0.))
    return changed


def _check(root, key, phase, exe=AGE, previous=None):
    folder = root/phase
    require((folder/"stage.age3d.at").read_bytes()==(root/"stage.age3d.at").read_bytes(),
            "Stage changed")
    frames, stats = _frames(folder, key,exe)
    ref = root.parent/"multiview"/(key+"-metrics.json")
    baseline = _read(ref) if phase=="before" and previous is None and ref.exists() else None
    if phase=="before" and previous is not None:
        require(sha256((folder/(key+".glb")).read_bytes()).hexdigest()==
                _read(previous/"controls"/(key+".at"))["glb_sha256"],"Paired V1 GLB mismatch")
        require((folder/(key+".age3d.at")).read_bytes()==(previous/"after"/(key+".age3d.at")).read_bytes(),
                "Paired V1 world mismatch")
    mesh, details = _glb(folder/(key+".glb"), stats, baseline)
    details["actions"] = _actions(key, mesh)
    details["local"] = _local(key, mesh)
    return mesh, dict(mesh=details, inspection=frames)


def verify(root,exe=AGE,previous=None):
    """Verify both complete phases. A missing or stale frame is an error."""
    root = Path(root).resolve()
    result = dict(frame_count=0, people={})
    for key in CENTRES:
        for ext in (".json", ".age3d.at"):
            require((root/"before"/(key+ext)).read_bytes()==(root/"after"/(key+ext)).read_bytes(),
                    "Lighting or cameras changed")
        before, first = _check(root,key,"before",exe,previous)
        after, second = _check(root,key,"after",exe)
        size = {name: second["mesh"][name]-first["mesh"][name]
                for name in ("vertices","triangles","glb_bytes")}
        require(first["mesh"]["sha256"]!=second["mesh"]["sha256"], "No GLB update")
        a,b = first["inspection"], second["inspection"]
        require(all(a["png_sha256"][name]!=b["png_sha256"][name] for name in VIEWS[:6]),
                "Unchanged nasal close-up")
        result["people"][key] = dict(before=first, after=second, delta=size,
                                     same_renderer=(a["backend"], a["adapter"])==(b["backend"], b["adapter"]),
                                     protected_max=_compare(key,before,after))
        result["frame_count"] += first["inspection"]["frames"]+second["inspection"]["frames"]
    return result


if __name__=="__main__":
    parser = ArgumentParser(description=__doc__)
    parser.add_argument("root",type=Path)
    parser.add_argument("--previous",type=Path)
    args=parser.parse_args()
    print(json.dumps(verify(args.root,previous=args.previous), indent=2, allow_nan=False))

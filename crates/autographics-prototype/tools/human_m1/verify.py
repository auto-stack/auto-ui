"""Read back AGE M1 binaries and pixels without modifying screenshots."""
import argparse
from hashlib import sha256
import json
from pathlib import Path
import struct

import numpy as np
from PIL import Image

from gallery import IDS, VIEWS

TIMES = dict(turn=.6, both=1.2, talk=1.8, expression=3., gaze=4.2, reset=4.8)


def require(condition, message):
    if not condition:
        raise ValueError(message)


def mesh_check(blob, info):
    require(sha256(blob).hexdigest() == info["sha256"], "GLB changed since export")
    magic, ver, length, size, kind = struct.unpack_from("<4sIIII", blob)
    require((magic, ver, length, kind) == (b"glTF", 2, len(blob), 0x4e4f534a), "GLB header")
    doc = json.loads(blob[20:20+size])
    nbytes, tag = struct.unpack_from("<II", blob, 20+size)
    data = memoryview(blob)[28+size:]
    require(nbytes == len(data) and tag == 0x004e4942, "Bad binary chunk")

    def read(index):
        acc = doc["accessors"][index]
        view = doc["bufferViews"][acc["bufferView"]]
        dtype = {5126:"<f4", 5121:"u1", 5125:"<u4"}[acc["componentType"]]
        width = dict(SCALAR=1, VEC2=2, VEC3=3, VEC4=4, MAT4=16)[acc["type"]]
        start = view.get("byteOffset",0)
        size = view["byteLength"]
        require("byteStride" not in view and not acc.get("byteOffset"), "Expected tightly packed data")
        a = np.frombuffer(data[start:start+size], dtype=dtype).reshape(acc["count"],width)
        require(np.isfinite(a).all(), "Nonfinite GLB data")
        return a

    skin = doc["skins"][0]
    require(skin["joints"] == [1,2], "Expected two diagnostic joints")
    bind = read(skin["inverseBindMatrices"]).reshape(2,4,4)
    require(np.allclose(bind[1,3,:3], -np.array(info["rotation_center"])), "Head bind offset")
    mesh = doc["meshes"][0]
    prim = mesh["primitives"][0]
    a = {key:read(idx) for key,idx in prim["attributes"].items()}
    p, w = a["POSITION"], a["WEIGHTS_0"]
    tri = read(prim["indices"]).reshape(-1,3)
    require(len(tri) == info["triangles"] and tri.max() < len(p) == info["render_rows"], "Bad index")
    require(all(len(buf)==len(p) for buf in a.values()), "Attribute length")
    require(np.allclose(np.linalg.norm(a["NORMAL"],axis=1),1,atol=1e-5), "Surface normals")
    require(a["JOINTS_0"].max() < 2 and w.min()>=0 and np.allclose(w.sum(1),1,atol=1e-6),
            "Bad skin influences")
    require(np.any((w[:,1]>0)&(w[:,1]<1)), "Missing neck transition")
    require(mesh["extras"]["targetNames"] == ["jaw_open","expression_01","gaze"], "Wrong controls")
    delta = [read(t["POSITION"]) for t in prim["targets"]]
    normals = [read(t["NORMAL"]) for t in prim["targets"]]
    rank = np.linalg.matrix_rank(np.array(delta).reshape(3,-1).astype(float))
    require(rank == 3, "Dependent controls")
    _, first, inverse = np.unique(p,axis=0,return_index=True,return_inverse=True)
    matches = first[inverse.ravel()]
    for field in [w,a["JOINTS_0"],a["NORMAL"],*delta,*normals]:
        require(np.allclose(field,field[matches],rtol=0,atol=1.e-6), "Split UV row disagreement")
    anim, = doc["animations"]
    require(anim["name"]=="probe", "Missing probe")
    rotation, morph = anim["samplers"]
    r, keys = read(rotation["output"]), read(morph["output"]).reshape(-1,3)
    require(np.allclose(read(morph["input"]).ravel(), np.arange(9)*.6)
            and np.array_equal(read(rotation["input"]),read(morph["input"])), "Probe times")
    expected = np.zeros((9,3))
    expected[2:4,0] = expected[5,1] = expected[7,2] = 1
    angles = np.degrees(2*np.arctan2(r[:,1],r[:,3]))
    require(np.array_equal(keys,expected) and np.allclose(angles,[0,30,30,0,0,0,0,0,0]), "Probe keys")
    height = float(np.ptp(p[:,1])*1000)
    return dict(rendered_height_mm=height, triangles=len(tri), coincident_rows=len(p)-len(first),
                controls_rank=int(rank), max_weight_error=float(np.abs(w.sum(1)-1).max()))


def frames(root, name):
    folder = root/name
    report = json.loads((folder/"report.json").read_text(encoding="utf8"))
    team = name == "team"
    wanted = {"lineup"} if team else set(VIEWS)
    subjects = set(IDS) if team else {name}
    require(report["passed"] is True and len(report["shots"])==len(wanted)
            and {s["name"] for s in report["shots"]} == wanted, name+" shot set")
    digests, images = {}, {}
    for s in report["shots"]:
        key = s["name"]
        require(s["file"] == key+".png" and not s["inspection"]["failures"], key+" inspection")
        require(set(s["subjects"]) == subjects and min(s["subjects"].values())>0, key+" missing subject")
        require(abs(s["time"]-TIMES.get(key,0)) < 1.e-5, key+" pose time")
        path = folder/s["file"]
        with Image.open(path) as im:
            require(im.size == ((2048,928) if team else (880,1080)), key+" dimensions")
            im.load()
            if key in TIMES or key=="face":
                images[key]=np.asarray(im,dtype=np.int16)[:,:,:3]
        digests[key]=sha256(path.read_bytes()).hexdigest()
    motion={}
    if not team:
        for key in TIMES:
            diff = np.abs(images["face"]-images[key])
            changed = int((diff.max(axis=2)>3).sum())
            require((diff.max()==0 if key=="reset" else changed>0), key+" activation/reset")
            motion[key]=dict(changed_pixels_gt3=changed, mae_rgb8=float(diff.mean()))
        require(len(set(digests.values())) == len(wanted)-1, "Unexpected duplicate shot")
    return dict(adapter=report["adapter"], backend=report["backend"], png_sha256=digests, motion=motion)


def verify(root):
    geo = json.loads((root/"geometry.json").read_text(encoding="utf8"))
    require(set(geo["people"])==set(IDS) and geo["team_frames"]==1, "Incomplete group")
    result = dict(meshes={},reports={},review="pending",frame_count=0)
    for name in (*IDS,"team"):
        if name!="team":
            row = geo["people"][name]
            require(row["coincident_max_delta"]<=1.e-6, name+" control seam")
            for pose in ("turn","combined"):
                d = row["poses"][pose]
                require(d["continuous"]["length_error_p95"] < d["hard_joint"]["length_error_p95"],
                        name+" neck comparison")
            result["meshes"][name]=mesh_check((root/(name+".glb")).read_bytes(),row)
        report = frames(root,name)
        result["reports"][name]=report
        result["frame_count"]+=len(report["png_sha256"])
    return result


if __name__=="__main__":
    parser=argparse.ArgumentParser(description=__doc__)
    parser.add_argument("root",type=Path)
    parser.add_argument("--write",action="store_true",help="Create verification.json once")
    args=parser.parse_args()
    result=verify(args.root)
    record=args.root/"verification.json"
    if args.write:
        with record.open("x",encoding="utf8") as out:
            json.dump(result,out,indent=2,allow_nan=False)
    elif record.is_file():
        require(json.loads(record.read_text(encoding="utf8"))==result, "Verification record mismatch")
    print(result["frame_count"],"AGE frames checked",result["meshes"])

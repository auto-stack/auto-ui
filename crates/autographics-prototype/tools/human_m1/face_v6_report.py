"""Read back the paired V5/V6 GLBs, AI-reference measurements and 100 AGE captures."""
from argparse import ArgumentParser
import json
from math import isfinite
from pathlib import Path

import numpy as np

from bake import AGE, call, shot, write_json
from face_v6_review import DOWNLOADS, FRAMES, PEOPLE, PHASES, cases, evidence_paths
from face_v6_views import MOTION
from mv_measure import digest, read_json, rgb
from nose_fit import CALIBRATE
from nose_soft_report import FIELDS
from nose_v4_report import measure_views, preserved, validate_study
from nose_v5_mesh import channel, parse
from nose_views import CENTRES, VIEWS as SHOTS
from verify import require
from verify_nose import _actions, _frames, _glb, _protected


def mesh_pair(actor, paths):
    """Same row order across V5/V6. Lip motion is intentionally editable."""
    anchors, signatures, protected = [], [], []
    for path in paths:
        doc, buf = parse(path.read_bytes())
        mesh, = doc["meshes"]
        prim, = mesh["primitives"]
        attr = prim["attributes"]
        anchors.append([doc["nodes"], doc["skins"], doc["animations"],
                        mesh["weights"], mesh["extras"]["targetNames"]])
        # Accessor bounds and offsets can move when changing shape keys.
        signatures.append({k:v for k,v in preserved(path).items()
                           if k not in ("layout", "morph_position_0", "morph_position_1")})
        p = channel(doc, buf, attr["POSITION"])
        w = channel(doc, buf, attr["WEIGHTS_0"])
        d = np.stack([channel(doc, buf, target["POSITION"]) for target in prim["targets"]])
        require(d.shape==(3,len(p),3) and p.shape==(len(w),3), "Invalid face buffers")
        protected.append(dict(p=p, w=w, d=d))
    require(anchors[0]==anchors[1] and signatures[0]==signatures[1],
            f"{actor}: altered topology, UV, skeleton, gaze or animation keys")
    a,b = protected
    require(a["p"].shape==b["p"].shape, f"{actor}: vertex count mismatch")
    eyes = _protected(actor, a)["eyes"]
    collar = (a["p"][:,1]<CENTRES[actor][1]-.080)&(a["w"][:,1]<1.)
    changes = {}
    for region, ids in (("eyes",eyes),("collar",collar)):
        require(ids.any(), f"{actor}: missing {region}")
        position = 1000*float(np.linalg.norm(a["p"][ids]-b["p"][ids],axis=-1).max())
        motion = 1000*float(np.linalg.norm(a["d"][:,ids]-b["d"][:,ids],axis=-1).max())
        require(max(position,motion)<.002, f"{actor}: {region} drift {position}, {motion} mm")
        changes[region] = dict(before_rows=int(ids.sum()), position_mm=position, action_mm=motion)
    return dict(preserved_sha256=signatures[0], protected_max=changes)


def motion_capture(root, key, phase, exe):
    folder = root/"motion"/phase
    for name in (key+".glb", "stage.age3d.at"):
        require(digest(folder/name)==digest(root/phase/name), f"{key}: changed motion asset {name}")
    scene = key+".age3d.at"
    require(digest(folder/scene)==digest(root/"motion"/"before"/scene), f"{key}: motion rig changed")
    live = call(exe,folder,"validate",scene)
    report = read_json(folder/key/"report.json")
    require(report["passed"] and live["passed"] and report["stats"]==live["stats"]
            and report["size"]==live["size"]==[1024,768] and report["ssaa"]==2
            and report["render_size"]==[2048,1536], f"{key}: invalid motion capture")
    for record in (report,live):
        require([s["name"] for s in record["shots"]]==list(MOTION), f"{key}: incorrect motion sequence")
    hashes = {}
    centre = np.array(CENTRES[key])+[.011,-.014,0.]
    for frame,camera in zip(report["shots"],live["shots"]):
        name = frame["name"]
        expected = shot(name,0,0,centre,.59,14.4,MOTION[name])
        for field in ("eye","target","fov","time"):
            require(np.allclose(expected[field],camera[field],atol=2e-6,rtol=0),
                    f"{key}/{name}: motion {field} changed")
        require(frame["file"]==name+".png" and not frame["inspection"]["failures"]
                and abs(frame["time"]-MOTION[name])<1e-6 and frame["subjects"][key]>0,
                f"{key}/{name}: failed motion inspection")
        path = folder/key/frame["file"]
        require(rgb(path).shape==(768,1024,3), f"{key}/{name}: incorrect image size")
        hashes[name] = digest(path)
    require(len(set(hashes.values()))==4, f"{key}: duplicate motion frame")
    return dict(frames=len(hashes), png_sha256=hashes, times=MOTION,
                backend=report["backend"], adapter=report["adapter"], ssaa=report["ssaa"],
                size=report["size"], scene_sha256=digest(folder/scene), world_sha256=live["stats"]["sha256"])


def same_device(pair, key):
    require(all(pair["before"][k]==pair["after"][k] for k in ("backend","adapter","ssaa","size")),
            f"{key}: unmatched render settings")


def validate_pair(root, key, actor, folders, exe, validation):
    paths = [f/(key+".glb") for f in folders]
    data = mesh_pair(actor, paths)
    if key in PEOPLE:
        require(actor==key and digest(folders[0]/(key+".json"))==digest(folders[1]/(key+".json")),
                f"{key}: changed actor or camera source")
        for phase, folder, path in zip(PHASES,folders,paths):
            frames, stats = _frames(folder,key,exe)
            mesh, details = _glb(path,stats)
            details["actions"] = _actions(key,mesh)
            data[phase] = dict(mesh=details, inspection=frames)
        old, new = (data[p]["mesh"] for p in PHASES)
        data["delta"] = {k:new[k]-old[k] for k in ("vertices","triangles","glb_bytes")}
        motion = {p:motion_capture(root,key,p,exe) for p in PHASES}
        same_device(motion,key)
        for phase in PHASES:
            require(all(motion[phase][k]==data[phase]["inspection"][k] for k in ("backend","adapter","ssaa")),
                    f"{key}: different motion renderer")
        validation["motion"][key] = motion
        data["same_renderer"] = True
        validation["people"][key] = data
        return data["before"]["inspection"]
    data.update({p:validate_study(f,key,exe) for p,f in zip(PHASES,folders)})
    same_device(data,key)
    validation["studies"][key] = data
    return data["before"]


def measure(key, plate, folders):
    item = measure_views(key,plate,folders,mandatory=False)
    usable = set(item["measured_views"])
    if key in PEOPLE:
        require(len(usable & set(CALIBRATE))>=3, f"{key}: fewer than three usable macro views")
    for phase in PHASES:
        errors = item["errors"][phase]
        require(set(errors)==usable and all(isfinite(e[k]) and e[k]>=0 for e in errors.values()
                                             for k in FIELDS), f"{key}: invalid image measurements")
    names = dict(reference="AI 参考", before="V5", after="V6")
    for view, missing in item["skipped"].items():
        sources = "、".join(names[s] for s in missing)
        item["views"][view]["note"] = sources+"的轮廓分割不稳定，保留目视对照，未计入均值。"
    return item


def check_case(root, exe, shape, frozen, validation, key, params, plate, dirs):
    previous = root.parent/"nose-v5-final"
    folders = [root/d for d in dirs]
    rec = read_json(root/params)
    require(rec["version"]==6 and rec["actor"] in PEOPLE and isinstance(rec["parameters"],dict),
            f"{key}: invalid V6 controls")
    glb, scene = key+".glb", key+".age3d.at"
    require(digest(previous/dirs[1]/glb)==digest(folders[0]/glb)==rec["source_sha256"]==frozen[key]["model"],
            f"{key}: invalid V5 baseline")
    require(digest(folders[1]/glb)==rec["glb_sha256"]!=rec["source_sha256"], f"{key}: stale V6 model")
    if "glb_sha256" in shape[key]:
        require(shape[key]["glb_sha256"]==rec["glb_sha256"],f"{key}: stale shape")
    require(digest(previous/plate)==digest(root/plate)==rec["reference_sha256"], f"{key}: reference drift")
    require(digest(exe)==rec["renderer_sha256"], f"{key}: different AGE renderer")
    require(digest(folders[0]/scene)==digest(folders[1]/scene)==rec["scene_sha256"],
            f"{key}: mismatched cameras or lighting")
    require(all(digest(f/"stage.age3d.at")==digest(root/"stage.age3d.at") for f in folders),
            f"{key}: different stage")
    original = validate_pair(root,key,rec["actor"],folders,exe,validation)
    require(original["png_sha256"]==frozen[key]["frames"], f"{key}: V5 baseline image drift")
    item = measure(key,root/plate,folders)
    item.update(summary=shape[key]["summary"], control_sha256=digest(root/params))
    for field in ("actor","parameters","reference_sha256","scene_sha256","source_sha256","glb_sha256"):
        item[field] = rec[field]
    if key not in PEOPLE:
        item["label"] = rec["label"]
    return item


def evaluate(root,exe=AGE):
    root,exe = Path(root).resolve(),Path(exe).resolve()
    for name in DOWNLOADS:
        require(isinstance(read_json(root/name),dict), f"Expected object in {name}")
    shape = read_json(root/"shape.json")
    frozen = read_json(root/"baseline.json")
    validation = dict(people={},studies={},motion={})
    report = dict(version=6,people={},studies={},renderer_sha256=digest(exe),validation=validation)
    for case in cases():
        key = case[0]
        section = "people" if key in PEOPLE else "studies"
        report[section][key] = check_case(root,exe,shape,frozen,validation,*case)
    counts = {}
    for section in FRAMES:
        records = (row[p] for row in validation[section].values() for p in PHASES)
        counts[section] = sum(r.get("inspection",r)["frames"] for r in records)
    require(counts==FRAMES, "Incomplete V6 comparisons")
    validation["frame_count"] = counts["people"]
    files = {name:digest(root/name) for name in (*evidence_paths(),"baseline.json","stage.age3d.at")}
    for phase in PHASES:
        for key in PEOPLE:
            masks = validation["people"][key][phase]["inspection"]["mask_sha256"]
            for i,view in enumerate(SHOTS):
                files[f"{phase}/{key}/masks/{i:03d}-00.png"] = masks[view]
    report.update(frames_by_section=counts,frame_count=sum(counts.values()),files_sha256=files)
    return report


def main():
    cli = ArgumentParser(description=__doc__)
    cli.add_argument("root",type=Path)
    cli.add_argument("--exe",type=Path,default=AGE)
    cli.add_argument("--write",action="store_true",help="Create report.json without replacing it")
    args = cli.parse_args()
    path = args.root/"report.json"
    if args.write and path.exists():
        raise FileExistsError(path)
    expected = None if args.write else read_json(path)
    result = json.loads(json.dumps(evaluate(args.root,args.exe),allow_nan=False))
    if args.write:
        write_json(path,result)
    else:
        require(result==expected,"V6 assets or measurements changed")
    print(result["frame_count"],"AGE frames","written" if args.write else "verified",path)


if __name__=="__main__":
    main()

"""Read back V6/V7 face pairs, 100 AGE frames and twelve relighting images."""
from argparse import ArgumentParser
import json
from pathlib import Path

import numpy as np

from bake import AGE,write_json
from face_v6_image import evaluate as measure_midface
from face_v6_report import measure as previous_measure,motion_capture,same_device
from face_v7_review import FRAMES,LIGHT_FILES,LIGHT_MANIFEST,LIGHTS,PEOPLE,PHASES,cases,evidence_paths
from face_v7_views import baseline
from face_v7_fit import PRIOR,compare_regions,scores
from mv_measure import digest,read_json,rgb
from nose_v4_report import preserved,validate_study
from nose_v5_mesh import channel,parse
from nose_views import CENTRES,VIEWS as SHOTS
from verify import require
from verify_nose import _actions,_frames,_glb


def mesh_pair(actor,paths):
    """Allow the eyelids and oral banks to change. Protect the actual gaze rows."""
    signature = []
    geometry = []
    for path in paths:
        doc,buf = parse(path.read_bytes())
        mesh, = doc["meshes"]
        prim, = mesh["primitives"]
        attr = prim["attributes"]
        buffers = {k:v for k,v in preserved(path).items()
                   if k not in ("layout","morph_position_0","morph_position_1")}
        signature.append((doc["nodes"],doc["skins"],doc["animations"],mesh["weights"],
                          mesh["extras"]["targetNames"],buffers))
        p = channel(doc,buf,attr["POSITION"])
        w = channel(doc,buf,attr["WEIGHTS_0"])
        d = np.stack([channel(doc,buf,t["POSITION"]) for t in prim["targets"]])
        require(d.shape==(3,len(p),3) and p.shape==(len(w),3) and np.isfinite(p).all()
                and np.isfinite(d).all(), f"{path}: invalid face buffers")
        geometry.append((p,w,d))
    require(signature[0]==signature[1],f"{actor}: changed topology, UV, binding, gaze or animation")
    (p,w,d),(q,_,e) = geometry
    require(p.shape==q.shape,f"{actor}: vertex count mismatch")
    eye = (d[2]!=0).any(1)
    collar = (p[:,1]<CENTRES[actor][1]-.080)&(w[:,1]<1.)
    changes = {}
    for region,mask in (("gaze",eye),("collar",collar)):
        require(mask.any(),f"{actor}: empty {region}")
        dist = 1000*float(np.linalg.norm(p[mask]-q[mask],axis=-1).max())
        motion = 1000*float(np.linalg.norm(d[:,mask]-e[:,mask],axis=-1).max())
        require(max(dist,motion)<.002,f"{actor}: {region} drift {dist}, {motion} mm")
        changes[region] = dict(before_rows=int(mask.sum()),position_mm=dist,action_mm=motion)
    return dict(preserved_sha256=signature[0][-1],protected_max=changes)


def validate_pair(root,key,actor,folders,exe,validation,frozen):
    paths = [f/(key+".glb") for f in folders]
    data = mesh_pair(actor,paths)
    if key in PEOPLE:
        require(actor==key and digest(folders[0]/(key+".json"))==digest(folders[1]/(key+".json")),
                f"{key}: changed actor or camera source")
        for phase,folder,path in zip(PHASES,folders,paths):
            frames,stats = _frames(folder,key,exe)
            mesh,details = _glb(path,stats)
            details["actions"] = _actions(key,mesh)
            data[phase] = dict(mesh=details,inspection=frames)
        old,new = (data[p]["mesh"] for p in PHASES)
        data["delta"] = {k:new[k]-old[k] for k in ("vertices","triangles","glb_bytes")}
        motion = {p:motion_capture(root,key,p,exe) for p in PHASES}
        same_device(motion,key)
        for phase in PHASES:
            require(all(motion[phase][k]==data[phase]["inspection"][k] for k in ("backend","adapter","ssaa")),
                    f"{key}: different motion renderer")
        require(motion["before"]["png_sha256"]==frozen["motion"],f"{key}: V6 motion frame drift")
        validation["motion"][key] = motion
        data["same_renderer"] = True
        validation["people"][key] = data
        before = data["before"]["inspection"]
    else:
        data.update({p:validate_study(f,key,exe) for p,f in zip(PHASES,folders)})
        same_device(data,key)
        require(data["after"]["ssaa"]==2,f"{key}: unexpected SSAA")
        validation["studies"][key] = data
        before = data["before"]
    require(before["png_sha256"]==frozen["frames"],f"{key}: V6 still frame drift")


def check_case(root,exe,shape,frozen,validation,key,params,plate,dirs):
    folders = [root/d for d in dirs]
    rec = read_json(root/params)
    require(rec["version"]==7 and rec["actor"] in PEOPLE and isinstance(rec["parameters"],dict),
            f"{key}: invalid V7 controls")
    glb,scene = key+".glb",key+".age3d.at"
    require(digest(folders[0]/glb)==rec["source_sha256"]==frozen["model"],f"{key}: invalid V6 baseline")
    require(digest(folders[1]/glb)==rec["glb_sha256"]!=rec["source_sha256"],f"{key}: stale V7 model")
    if "glb_sha256" in shape:
        require(shape["glb_sha256"]==rec["glb_sha256"],f"{key}: stale geometry")
    require(digest(root/plate)==rec["reference_sha256"]==frozen["reference"],f"{key}: reference drift")
    require(digest(exe)==rec["renderer_sha256"],f"{key}: different AGE renderer")
    require(digest(folders[0]/scene)==digest(folders[1]/scene)==rec["scene_sha256"],f"{key}: camera drift")
    require(all(digest(f/"stage.age3d.at")==digest(root/"stage.age3d.at") for f in folders),
            f"{key}: stage changed")
    validate_pair(root,key,rec["actor"],folders,exe,validation,frozen)
    item = previous_measure(key,root/plate,folders)
    frame=read_json(root/"midface.json")["cases"][key]
    terms={**frame["profile"]["errors"],**frame["front"]["errors"]}
    old,new=[scores({name:v[stage] for name,v in terms.items()},item["errors"][stage])
             for stage in ("before","after")]
    drift=[item["errors"]["after"][v]["curve"]-item["errors"]["before"][v]["curve"]
           for v in item["measured_views"]]
    proof=compare_regions(old,new,drift,read_json(PRIOR)["gates"])
    require(not proof["excess"] and proof["before"]==rec["regression"]["before"]
            and proof["after"]==rec["regression"]["after"]
            and item["errors"]["after"].keys()==rec["regression"]["nasal"].keys(),
            key+" regional regression or stale fitted result")
    item["joint_fit"]=proof
    labels = dict(reference="AI 参考",before="V6",after="V7")
    for view,missing in item["skipped"].items():
        names = "、".join(labels[s] for s in missing)
        item["views"][view]["note"] = names+"的轮廓分割不稳定，保留目视对照，未计入均值。"
    item.update(summary=shape["summary"],control_sha256=digest(root/params))
    for field in ("actor","parameters","reference_sha256","scene_sha256","source_sha256","glb_sha256"):
        item[field] = rec[field]
    if key not in PEOPLE:
        item["label"] = rec["label"]
    return item


def lights(root):
    files = read_json(root/LIGHT_MANIFEST)["files"]
    require(set(files)==set(LIGHT_FILES),"Missing or unexpected lighting image")
    for name in LIGHT_FILES:
        require(digest(root/name)==files[name] and rgb(root/name).shape==(768,1024,3),
                "Invalid relighting image "+name)
    for key in PEOPLE:
        for phase in PHASES:
            hashes = {files[f"lights/{lamp}/{phase}_{key}.png"] for lamp in LIGHTS}
            require(len(hashes)==len(LIGHTS),f"{key}: identical lighting views")
    return dict(frames=len(files),size=[1024,768],manifest_sha256=digest(root/LIGHT_MANIFEST),png_sha256=files)


def evaluate(root,exe=AGE):
    root,exe = Path(root).resolve(),Path(exe).resolve()
    frozen = read_json(root/"baseline.json")
    # Verification never recreates a missing screenshot.
    baseline(root,exe,verify_only=True)
    shape = read_json(root/"shape.json")
    data = read_json(root/"validation.json")["cases"]
    require(set(data)==set(frozen)==set(shape) and all(isinstance(x["summary"],list) for x in data.values()),
            "Expected five V7 case summaries")
    require(read_json(root/"midface.json")==measure_midface(root),"Stale V6/V7 midface measurements")
    validation = dict(people={},studies={},motion={},lights=lights(root))
    report = dict(version=7,people={},studies={},renderer_sha256=digest(exe),validation=validation)
    for case in cases():
        key = case[0]
        section = "people" if key in PEOPLE else "studies"
        report[section][key] = check_case(root,exe,shape[key],frozen[key],validation,*case)
    counts = {}
    for section in FRAMES:
        records = (row[p] for row in validation[section].values() for p in PHASES)
        counts[section] = sum(r.get("inspection",r)["frames"] for r in records)
    require(counts==FRAMES,"Incomplete V7 comparisons")
    files = {n:digest(root/n) for n in (*evidence_paths(),"baseline.json","stage.age3d.at")}
    for phase in PHASES:
        for key in PEOPLE:
            masks = validation["people"][key][phase]["inspection"]["mask_sha256"]
            for i,view in enumerate(SHOTS):
                files[f"{phase}/{key}/masks/{i:03d}-00.png"] = masks[view]
    report.update(frames_by_section=counts,frame_count=sum(counts.values()),files_sha256=files,
                  lighting_frame_count=len(LIGHT_FILES),total_frames=sum(counts.values())+len(LIGHT_FILES))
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
        require(result==expected,"V7 assets or measurements changed")
    print(result["frame_count"],"AGE frames +",result["lighting_frame_count"],
          "lighting images","written" if args.write else "verified",path)


if __name__=="__main__":
    main()

"""Read back V7/V8 face pairs, 160 AGE frames and twelve relighting images."""
from argparse import ArgumentParser
import json
from pathlib import Path

import numpy as np

from bake import AGE,write_json
from face_v6_image import evaluate as measure_midface
from face_v6_report import measure as previous_measure,motion_capture,same_device
from face_v8_review import FRAMES,LIGHT_FILES,LIGHT_MANIFEST,LIGHTS,PEOPLE,PHASES,cases,evidence_paths
from face_v8_views import baseline
from face_v8_whole import capture as portrait,ANGLES
from face_v8_verify import summary as verify_mesh
from face_v8_compare import evaluate as compare_head
from face_v7_fit import PRIOR,compare_regions,scores
from mv_measure import digest,read_json,rgb
from nose_v4_report import validate_study
from nose_v5_mesh import channel,parse
from nose_views import CENTRES,VIEWS as SHOTS
from verify import require
from verify_nose import _actions,_frames,_glb


def loaded(path,stats):
    doc,buf=parse(path.read_bytes())
    mesh=doc["meshes"][0]
    prim=mesh["primitives"][0]
    p=channel(doc,buf,prim["attributes"]["POSITION"])
    w=channel(doc,buf,prim["attributes"]["WEIGHTS_0"])
    f=channel(doc,buf,prim["indices"]).reshape(-1,3)
    delta=np.stack([channel(doc,buf,d["POSITION"]) for d in prim["targets"]])
    require(stats["skin_vertices"]==len(p) and stats["unique_triangles"]==len(f)+12 and
            len(delta)==4,"AGE mesh statistics or target mismatch")
    return dict(p=p,w=w,d=delta[:3],pivot=np.array(doc["nodes"][2]["translation"])),dict(
        vertices=len(p),triangles=len(f),glb_bytes=path.stat().st_size,sha256=digest(path),
        controls=mesh["extras"]["targetNames"],peak_mm=(1000*np.linalg.norm(delta,axis=2).max(1)).tolist())


def validate_pair(root,key,actor,folders,exe,validation,frozen):
    paths = [f/(key+".glb") for f in folders]
    data = {}
    pair={phase:portrait(root,key,phase,exe) for phase in PHASES}
    require(pair["before"]["adapter"]==pair["after"]["adapter"] and pair["before"]["backend"]==pair["after"]["backend"],
            "Changed portrait hardware")
    validation["whole"][key]=pair
    if key in PEOPLE:
        require(actor==key and digest(folders[0]/(key+".json"))==digest(folders[1]/(key+".json")),
                f"{key}: changed actor or camera source")
        for phase,folder,path in zip(PHASES,folders,paths):
            frames,stats = _frames(folder,key,exe)
            mesh,details = _glb(path,stats) if phase=="before" else loaded(path,stats)
            details["actions"] = _actions(key,mesh)
            data[phase] = dict(mesh=details,inspection=frames)
        old,new = (data[p]["mesh"] for p in PHASES)
        data["delta"] = {k:new[k]-old[k] for k in ("vertices","triangles","glb_bytes")}
        motion = {p:motion_capture(root,key,p,exe) for p in PHASES}
        same_device(motion,key)
        for phase in PHASES:
            require(all(motion[phase][k]==data[phase]["inspection"][k] for k in ("backend","adapter","ssaa")),
                    f"{key}: different motion renderer")
        require(motion["before"]["png_sha256"]==frozen["motion"],f"{key}: V7 motion frame drift")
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
    require(before["png_sha256"]==frozen["frames"],f"{key}: V7 still frame drift")


def check_case(root,exe,shape,frozen,validation,key,params,plate,dirs):
    folders = [root/d for d in dirs]
    rec = read_json(root/params)
    require(rec["version"]==8 and rec["actor"] in PEOPLE and isinstance(rec["parameters"],dict),
            f"{key}: invalid V8 controls")
    glb,scene = key+".glb",key+".age3d.at"
    require(digest(folders[0]/glb)==rec["source_sha256"]==frozen["model"],f"{key}: invalid V7 baseline")
    require(digest(folders[1]/glb)==rec["glb_sha256"]!=rec["source_sha256"],f"{key}: stale V8 model")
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
    reference=read_json(root.parent/"face-v7-review"/"report.json")
    old_case=reference["people" if key in PEOPLE else "studies"][key]
    require(set(item["measured_views"])==set(old_case["measured_views"]) and
            not proof["excess"],key+" regression or missing original measurement")
    old_face=read_json(root.parent/"face-v7-review"/"midface.json")["cases"][key]
    require(all(frame[v]["ok"] for v in old_face if old_face[v]["ok"]),key+" missing original portrait")
    item["joint_fit"]=proof
    labels = dict(reference="AI 参考",before="V7",after="V8")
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
            "Expected five V8 case summaries")
    require(read_json(root/"midface.json")==measure_midface(root),"Stale V7/V8 midface measurements")
    verify_mesh(root,False)
    whole=read_json(root/"whole.json")
    require(whole==json.loads(json.dumps(compare_head(root),allow_nan=False)) and
            digest(root/"refs/adult-face.png")==whole["reference_sha256"],"Stale portrait results")
    validation = dict(people={},studies={},motion={},whole={},lights=lights(root))
    report = dict(version=8,people={},studies={},renderer_sha256=digest(exe),validation=validation)
    for case in cases():
        key = case[0]
        section = "people" if key in PEOPLE else "studies"
        report[section][key] = check_case(root,exe,shape[key],frozen[key],validation,*case)
    counts = {}
    for section in FRAMES:
        records = (row[p] for row in validation[section].values() for p in PHASES)
        counts[section] = sum(r.get("inspection",r)["frames"] for r in records)
    require(counts==FRAMES,"Incomplete V8 comparisons")
    files = {n:digest(root/n) for n in (*evidence_paths(),"baseline.json","stage.age3d.at")}
    for phase in PHASES:
        for key in PEOPLE:
            masks = validation["people"][key][phase]["inspection"]["mask_sha256"]
            for i,view in enumerate(SHOTS):
                files[f"{phase}/{key}/masks/{i:03d}-00.png"] = masks[view]
    report.update(frames_by_section=counts,frame_count=sum(counts.values()),files_sha256=files,
                  lighting_frame_count=len(LIGHT_FILES),whole_frame_count=len(frozen)*2*len(ANGLES),
                  total_frames=sum(counts.values())+len(LIGHT_FILES)+len(frozen)*2*len(ANGLES))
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
        require(result==expected,"V8 assets or measurements changed")
    print(result["frame_count"]+result["whole_frame_count"],"AGE frames +",result["lighting_frame_count"],
          "lighting images","written" if args.write else "verified",path)


if __name__=="__main__":
    main()

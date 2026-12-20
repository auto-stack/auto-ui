"""Re-measure actual AGE frames after freezing controls. Never change parameters here."""
import argparse
from pathlib import Path
import numpy as np

from bake import write_json
from multiview import ALL, POSE, compare_features
from mv_measure import FIT,HOLDOUT,renders,references,read_json,digest,silhouette
from verify import mesh_check,require
from verify_revision import frames,GROUPS,VIEWS

LABELS=dict(ipd="眼间距",eye_width="眼裂宽",eye_open="眼裂高",brow_height="眉眼距",
            nose_width="鼻翼宽",mouth_width="口宽",lip_height="唇高",jaw_width="下颌宽",
            chin_width="颏宽",eye_nose="眼至鼻底",eye_mouth="眼至口",eye_chin="眼至颏",
            nose_y="鼻尖高度",brow="眉弓",bridge="鼻根",ridge="鼻梁",base="鼻底",
            upper="上唇",lower="下唇",chin="颏点", shoulder="肩部",chest="胸部",
            waist="腰部",hip="髋部",knee="膝部",calf="小腿",arm_span="双手跨度",stance="站距")
GROUP={"head_fit":["face","profile"], "head_holdout":["oblique"],
       "body_fit":["front","side"], "body_holdout":["back"]}


def combine(views,names):
    common=[v for v in names if views[v]["n"]>0]
    result=dict(views=common,n=sum(views[v]["n"] for v in common))
    for phase in ("before","after"):
        result[phase]=float(np.mean([views[v][phase] for v in common])) if common else None
    return result


def describe(view,row,target,actual):
    if not row["n"]:
        return "无法可靠测量，本镜头只做目视对照。"
    k=max(row["values"],key=lambda f:abs(row["values"][f]["after"]-row["values"][f]["reference"]))
    d=row["values"][k]
    note=f'最大剩余差为{LABELS[k]}，归一化差值 {100*(d["after"]-d["reference"]):+.2f} 个百分点。'
    if view=="oblique":
        note+=f'估计偏航角分别为 {target["yaw_deg"]:+.0f}° 和 {actual["yaw_deg"]:+.0f}°。角度或朝向不同也会影响读数。'
    elif view=="side":
        note+="手臂位置可能影响侧向轮廓。"
    elif view in ("front","back"):
        note+="仅比较可见轮廓，衣服遮挡时不能据此推算围度。"
    return note


def integrity(root):
    frozen=read_json(root/"frozen.json")
    meta=read_json(root/"metadata.json")
    require(set(meta["people"])==set(ALL),"Incomplete result")
    require(meta["tool_sha256"]==frozen["renderer_sha256"],"Wrong AGE build")
    results=dict(meshes={},frames={},frame_count=0,mask_count=0)
    for key in (*ALL,*GROUPS):
        check=frames(root,key,meta["ssaa"],VIEWS if key in ALL else ["lineup"])
        results["frames"][key]=check
        report=read_json(root/key/"report.json")
        results["frame_count"]+=len(check["shots"])
        for shot in report["shots"]:
            for who in shot["subjects"]:
                silhouette(root/key,report,shot["name"],who)
                results["mask_count"]+=1
        if key in ALL:
            rec=root/"controls"/(key+".at")
            require(frozen["presets"][key]==digest(rec),"Controls changed after fit")
            control=read_json(rec)
            require(control["actor"]==control["head"]["key"]==control["body"]["key"]==key,
                    "Wrong controls for actor")
            require(control["source_mesh_sha256"]==digest(root.parent/"revision2"/(key+".glb")),
                    "Changed baseline model")
            require(digest(root/"stage.age3d.at")==digest(root.parent/"revision2"/"stage.age3d.at"),
                    "Changed studio")
            require(read_json(root/(key+".json"))==read_json(root.parent/"revision2"/(key+".json")),
                    key+" camera, lighting or time mismatch")
            info=meta["people"][key]
            verified=mesh_check((root/(key+".glb")).read_bytes(),info)
            require(info["coincident_max_delta"]<1e-6 and info["jaw_control_mm"]["lip_drop"]>0,
                    "Seam or articulation regression")
            require(abs(info["jaw_control_mm"]["chin_dz"]) <= .231*info["jaw_control_mm"]["lip_drop"],
                    "Excessive chin retreat")
            if key[0] in "cs":
                require(info["variant"]["wardrobe"]=="tracksuit","Age-appropriate outfit changed")
                require(info["anthropometry"]["waist_hip_after_mm"] is None,"Covered measurement leak")
                axes=read_json(rec)["body"]["coefficients"]
                require(all(axes[part+"_"+dim]==0 for part in ("chest","waist","hip") for dim in "xz"),
                        "Covered torso inferred")
            results["meshes"][key]=verified
    require(results["frame_count"]==146 and results["mask_count"]==152,"Missing check")
    return results


def evaluate(root):
    frozen=read_json(root/"frozen.json")
    layout=frozen["layout"]
    controls=root/"controls"
    results=dict(people={},aggregate={},units="100 x mean absolute normalized difference",
                 withheld=list(HOLDOUT),refs=layout["sources"])
    meta=read_json(root/"metadata.json")
    for key in ALL:
        rec=read_json(controls/(key+".at"))
        require(digest(controls/(key+".at"))==frozen["presets"][key],"Unfrozen parameters")
        before=renders(root/"before",key,FIT+HOLDOUT)
        target=references(root,layout,key,FIT+HOLDOUT)
        actual=renders(root,key,FIT+HOLDOUT)
        observation=read_json(root/"observations"/(key+".json"))
        # Repeated inference can differ at subpixel level on another CPU.
        for view in FIT:
            for measured,orig in ((before,observation["before"]),(target,observation["goal"])):
                a,b=measured[view]["features"],orig[view]["features"]
                require(a.keys()==b.keys() and all(abs(a[k]-b[k])<.0001 for k in a),"Changed reconstructions")
        info=meta["people"][key]
        item=dict(views={},label=read_json(root.parent/"revision2/metadata.json")["people"][key]["label"],
                  parameters={"脸型控制位移（mm）":rec["head"]["coefficients_mm"],
                              "身体形变比例":rec["body"]["coefficients"],
                              "姿态跨度占身高比例":rec["body"]["pose"],
                              "脸部、身体采用的调整幅度":[rec["head"]["damping"],rec["body"]["damping"]]},
                  anthropometry=info["anthropometry"],observations=dict(reference=target,before=before,after=actual))
        for view in FIT+HOLDOUT:
            metric=compare_features(view,target[view],before[view],actual[view])
            metric.update(**layout["people"][key][view],role="holdout" if view in HOLDOUT else "fit",
                          note=describe(view,metric,target[view],actual[view]))
            if view in ("front","back"):
                metric["pose"]=compare_features(view,target[view],before[view],actual[view],POSE)
            item["views"][view]=metric
        item["summary"]={name:combine(item["views"],views) for name,views in GROUP.items()}
        results["people"][key]=item
        print(key," ".join(f'{x["before"]:.3f}->{x["after"]:.3f}' if x["n"] else "missing"
                           for x in item["summary"].values()),flush=True)
    for name in GROUP:
        rows=[x["summary"][name] for x in results["people"].values() if x["summary"][name]["n"]]
        count=len(rows)
        avg=lambda k:float(np.mean([r[k] for r in rows])) if rows else None
        results["aggregate"][name]=dict(count=count,before=avg("before"),after=avg("after"),
            better=sum(t["after"]<t["before"] for t in rows),worse=sum(t["after"]>t["before"] for t in rows))
    return results


if __name__=="__main__":
    parser=argparse.ArgumentParser(description=__doc__)
    parser.add_argument("root",type=Path)
    parser.add_argument("--write",action="store_true")
    options=parser.parse_args()
    result=integrity(options.root)
    print(result["frame_count"],"frames",result["mask_count"],"subject masks")
    report=evaluate(options.root)
    print(report["aggregate"])
    if options.write:
        write_json(options.root/"integrity.json",result)
        write_json(options.root/"fit-report.json",report)
    elif (options.root/"fit-report.json").is_file():
        require(report==read_json(options.root/"fit-report.json"),"Measurement report mismatch")
        require(result==read_json(options.root/"integrity.json"),"Changed captures")

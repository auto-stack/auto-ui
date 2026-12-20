"""Supplemental camera sensitivity check. No calls to any shape solver."""
from pathlib import Path
import argparse
from tempfile import TemporaryDirectory
import shutil

import numpy as np

from bake import AGE, atom, call, shot, write_json
from mv_measure import read_json,digest,rgb
from face_observe import observe
from multiview import ALL, compare_features


def aligned(root,exe):
    frozen=read_json(root/"frozen.json")
    fit=read_json(root/"fit-report.json")
    before=root.parent/"revision2"
    out=root/"matched"
    if frozen["renderer_sha256"]!=digest(exe):
        raise ValueError("Renderer changed")
    if out.exists():
        raise ValueError("Use a fresh matched directory to preserve existing captures")
    meta=read_json(root/"metadata.json")
    for key in ALL:
        if (digest(root/(key+".glb"))!=meta["people"][key]["sha256"]
                or digest(before/(key+".glb"))!=read_json(root/"controls"/(key+".at"))["source_mesh_sha256"]):
            raise ValueError("Changed actor mesh: "+key)
    out.mkdir()
    results={}
    for key in ALL:
        if digest(root/"controls"/(key+".at"))!=frozen["presets"][key]:
            raise ValueError("Controls changed")
        data=fit["people"][key]["observations"]
        target=data["reference"]["oblique"]
        original=data["before"]["oblique"]
        if not (target["ok"] and original["ok"] and abs(original["yaw_deg"])>1):
            raise ValueError("Missing reliable yaw for "+key)
        # One estimate calibrated using the original geometry and the plate.
        # The postfit yaw cannot influence this camera.
        angle=45*target["yaw_deg"]/original["yaw_deg"]
        if not 8 < abs(angle)<75:
            raise ValueError("Unsupported angle")
        world=read_json(before/(key+".json"))
        cam,=[c for c in world["shots"] if c["name"]=="oblique"]
        center=np.array(cam["target"])
        view=shot("matched",angle,0.,center,np.linalg.norm(np.array(cam["eye"])-center),cam["fov"])
        view["subjects"]=[key]
        world["shots"]=[view]
        observations={}
        for tag,base in (("before",before),("after",root)):
            parent=out/tag
            parent.mkdir(exist_ok=True)
            folder=parent/key
            with TemporaryDirectory(dir=parent) as d:
                work=Path(d)
                for p in ["stage.age3d.at",key+".glb"]:
                    shutil.copyfile(base/p,work/p)
                atom(exe,work,key,world)
                report=call(exe,work,"check",key+".age3d.at",folder.resolve(),"--ssaa",2)
                if not report["passed"] or not report["shots"][0]["subjects"][key]:
                    raise ValueError("No visible subject")
            measured=observe(rgb(folder/"matched.png"),"oblique")
            if not measured["ok"]:
                raise ValueError("Could not measure matched view for "+key)
            measured["sha256"]=digest(folder/"matched.png")
            observations[tag]=measured
        results[key]=dict(azimuth_deg=angle,target_yaw=target["yaw_deg"],view=view,
                          before_yaw=observations["before"]["yaw_deg"],after_yaw=observations["after"]["yaw_deg"],
                          measurements=observations,
                          metric=compare_features("oblique",target,observations["before"],observations["after"]))
        r=results[key]
        print(key,round(angle,1),round(target["yaw_deg"],1),r["before_yaw"],r["after_yaw"],
              r["metric"]["before"],r["metric"]["after"],flush=True)
    write_json(out/"angles.json",results)


if __name__=="__main__":
    cli=argparse.ArgumentParser(description=__doc__)
    cli.add_argument("root",type=Path)
    cli.add_argument("--exe",type=Path,default=AGE)
    args=cli.parse_args()
    aligned(args.root.resolve(),args.exe.resolve())

"""Same-camera AGE lighting tests plus a material-only control with identical geometry."""
from argparse import ArgumentParser
from pathlib import Path
import shutil

import numpy as np

from bake import AGE,call,atom,write_json
from face_v7_review import LIGHTS,PEOPLE
from mv_measure import digest,read_json,rgb
from nose_v5_mesh import parse,repack
from verify import require

SUN={"left":[-.73,.58,.46],"right":[.73,.58,.46],"grazing":[-.94,.31,.05]}


def scene_for(root,key,light):
    scene=read_json(root/"motion"/"before"/(key+".json"))
    rest=scene["shots"][0]
    require(rest["name"]=="rest" and rest["time"]==0,"Expected neutral rig")
    scene.update(shots=[dict(rest,name=light)])
    env=scene["environment"]
    env.update(sun=SUN[light],sun_color=[1.,1.,1.],sun_energy=2.0,
               shadow_center=rest["target"],shadow_radius=.5,shadow_size=4096)
    for lamp in env["lights"]:
        lamp["energy"]*=.29
    return scene


def ablation(v6,v7):
    """Keep V7 vertex appearance, replace V7 material and its image buffers with V6."""
    doc,buf=parse(v7.read_bytes())
    src,raw=parse(v6.read_bytes())
    for key in ("materials","images","textures"):
        doc[key]=src[key]
    require(len(doc["bufferViews"])==len(src["bufferViews"])+1,"Unexpected texture layout")
    doc["bufferViews"].pop()
    for image in doc["images"]:
        i=image["bufferView"]
        view=src["bufferViews"][i]
        a,n=view["byteOffset"],view["byteLength"]
        doc["bufferViews"][i].update(byteOffset=len(buf),byteLength=n)
        buf=buf+raw[a:a+n]
    return repack(doc,buf,{})


def run(root,exe,write):
    out=root/"lights"
    work=root.parent/"face-v7-lab"/"light-scenes"
    files,measures={},{}
    for key in PEOPLE:
        original,new=[root/phase/(key+".glb") for phase in ("before","after")]
        models=dict(before=original.read_bytes(),after=new.read_bytes(),control=ablation(original,new))
        measures[key]={}
        for light in LIGHTS:
            scene=scene_for(root,key,light)
            shots={}
            for phase,blob in models.items():
                where=work/phase/key
                where.mkdir(exist_ok=True,parents=True)
                path=where/(key+".glb")
                if write and not path.exists():
                    path.write_bytes(blob)
                    shutil.copyfile(root/"stage.age3d.at",where/"stage.age3d.at")
                require(path.read_bytes()==blob and digest(where/"stage.age3d.at")==digest(root/"stage.age3d.at"),
                        "Lighting source drift")
                recipe=light+".age3d.at"
                if write and not (where/recipe).exists():
                    atom(exe,where,light,scene)
                require(read_json(where/(light+".json"))==scene and
                        digest(where/recipe)==digest(work/"before"/key/recipe),"Mismatched light rig")
                dst=where/light
                if not (dst/"report.json").is_file():
                    require(write,"Missing light capture")
                    call(exe,where,"check",recipe,dst,"--ssaa",2)
                live=call(exe,where,"validate",recipe)
                report=read_json(dst/"report.json")
                require(report["passed"] and live["passed"] and report["stats"]==live["stats"] and
                        report["ssaa"]==2 and report["size"]==[1024,768],"Lighting check failed")
                shot,=report["shots"]
                require(shot["name"]==light and shot["subjects"][key]>0 and
                        not shot["inspection"]["failures"],"Missing actor")
                png=dst/shot["file"]
                shots[phase]=rgb(png).astype(float)
                if phase!="control":
                    target=out/light/(phase+"_"+key+".png")
                    if write and not target.exists():
                        target.parent.mkdir(parents=True,exist_ok=True)
                        shutil.copyfile(png,target)
                    require(digest(png)==digest(target),"Changed light PNG")
                    files[target.relative_to(root).as_posix()]=digest(target)
            # Fixed windows in the original motion rig. Effect magnitude only.
            change=abs(shots["after"]-shots["control"]).mean(2)
            masks=dict(cheek=(201,260,312,403),upper_lip=(390,464,510,493),bridge=(430,190,481,268))
            values={}
            for name,(x,y,r,b) in masks.items():
                q=change[y:b,x:r]
                values[name]=dict(rect=[x,y,r,b],mae=float(q.mean()),p95=float(np.percentile(q,95)))
            require(values["cheek"]["mae"]>.03 and values["upper_lip"]["mae"]>.03,"No material response")
            measures[key][light]=dict(regions=values,scene_sha256=digest(where/recipe),
                   device=report["adapter"],backend=report["backend"])
            print(key,light,[round(v["mae"],3) for v in values.values()],flush=True)
    result=dict(files=files,metrics=measures,sun=SUN,renderer_sha256=digest(exe),
                control="V7 geometry, vertex colour and animation with V6 ORM, no new pigment. Mean absolute RGB change on 0-255.")
    if write:
        write_json(out/"lighting.json",result)
    else:
        require(result==read_json(out/"lighting.json"),"Stale material evidence")


if __name__=="__main__":
    cli=ArgumentParser(description=__doc__)
    cli.add_argument("root",type=Path)
    cli.add_argument("--exe",type=Path,default=AGE)
    cli.add_argument("--write",action="store_true")
    args=cli.parse_args()
    run(args.root.resolve(),args.exe.resolve(),args.write)

"""Repeatable V3 three-way lighting probes from the fixed AGE 30-degree low shot."""
from argparse import ArgumentParser
from copy import deepcopy
from pathlib import Path
import shutil
from tempfile import TemporaryDirectory

import numpy as np
from scipy.ndimage import gaussian_filter

from bake import AGE, WORK, atom, call, write_json
from mv_measure import digest, read_json, rgb
from nose_measure import measure
from nose_views import CENTRES, SIDE
from verify import require

PHASES = ("before", "after")
DIRECTIONS = {"left":[-.78,.12,.62], "right":[.78,.12,.62], "top":[0.,.90,.44]}


def scene_for(source, direction):
    scene = deepcopy(source)
    camera, = [s for s in scene["shots"] if s["name"] == "low"]
    scene["shots"] = [dict(camera,name=direction)]
    env = scene["environment"]
    # Symmetric incident directions, equal energy and unchanged cameras.
    env.update(sun=DIRECTIONS[direction],sun_color=[1.,1.,1.],sun_energy=1.75)
    for item in env["lights"]:
        item["energy"] *= .35
    return scene


def capture(folder, exe, scene, direction):
    recipe = folder/(direction+".age3d.at")
    # A pending AGE run never becomes a completed record. Completed probes
    # can be reused when resuming an interrupted multi-scene run.
    if not recipe.exists():
        atom(exe,folder,direction,scene)
    record = folder/(direction+"-report.json")
    if record.exists():
        return
    with TemporaryDirectory(dir=folder) as scratch:
        out = Path(scratch)/"shot"
        report = call(exe,folder,"check",recipe.name,out,"--ssaa",2)
        require(report["passed"] and report == read_json(out/"report.json"), "AGE check failed")
        name = direction+".png"
        shutil.copyfile(out/name, folder/name)
        write_json(record,report)


def validate(root, key, phase, direction, exe, render):
    folder = root/"lights"/phase/key
    original = root/phase
    if render:
        folder.mkdir(parents=True,exist_ok=True)
    for filename in (key+".glb","stage.age3d.at"):
        src,dst = original/filename,folder/filename
        if render and not dst.exists():
            shutil.copyfile(src,dst)
        require(digest(src)==digest(dst),"Changed lighting input "+filename)
    scene = scene_for(read_json(original/(key+".json")),direction)
    if render:
        capture(folder,exe,scene,direction)
    recipe = folder/(direction+".age3d.at")
    require(read_json(folder/(direction+".json"))==scene, "Changed lighting recipe")
    require(digest(recipe)==digest(root/"lights"/"before"/key/recipe.name),"Changed light or camera")
    report = read_json(folder/(direction+"-report.json"))
    live = call(exe,folder,"validate",recipe.name)
    require(live["passed"] and report["passed"] and live["stats"]==report["stats"],"Stale AGE record")
    shot, = report["shots"]
    cam, = live["shots"]
    name = direction+".png"
    require(shot["name"]==cam["name"]==direction and shot["file"]==name
            and shot["subjects"][key]>0 and not shot["inspection"]["failures"]
            and report["ssaa"]==2 and report["size"]==[SIDE,SIDE]
            and report["render_size"]==[2*SIDE]*2, "Invalid lighting probe")
    for field in ("eye","target","fov","time"):
        require(np.allclose(cam[field],scene["shots"][0][field],rtol=0.,atol=2.e-6),"Camera mismatch")
    pixels = rgb(folder/name)
    require(pixels.shape==(SIDE,SIDE,3),"Unexpected dimensions")
    info = dict(png_sha256=digest(folder/name),scene_sha256=digest(recipe),
                model_sha256=digest(folder/(key+".glb")),report_sha256=digest(folder/(direction+"-report.json")),
                world_sha256=live["stats"]["sha256"],backend=report["backend"],adapter=report["adapter"],
                texture_bytes=report["stats"]["model_texture_bytes"])
    return pixels,info


def regions(original):
    """Freeze sampling windows to the V2 reference lighting, not the relit dark blobs."""
    obs = measure(original,"low")
    require(obs["ok"],"Cannot anchor V2 low shot")
    left,right = (np.array(obs["points"][k]) for k in ("center_l","center_r"))
    y,x = np.indices(original.shape[:2],dtype=float)
    span = float(np.linalg.norm(right-left))
    cx,cy = .5*(left+right)
    d = np.minimum(*(np.hypot(x-px,y-py) for px,py in (left,right)))
    def disk(dx,dy,r):
        return np.hypot((x-cx)/span-dx,(y-cy)/span-dy)<r
    masks = dict(field=disk(0.,-.26,.92),tip=disk(0.,-.45,.22),
                 wing_l=disk(-.79,.035,.095),wing_r=disk(.79,.035,.095),
                 core=d<.055*span,edge=(d>.10*span)&(d<.325*span))
    require(all(m.sum()>100 for m in masks.values()),"Invalid projected nasal windows")
    return masks,dict(centres_px=[left.tolist(),right.tolist()],span_px=span,
                      pixels={k:int(region.sum()) for k,region in masks.items()})


def metrics(image,masks):
    # Report screen-code luma, not irradiance or physical luminance.
    y = image.astype(float) @ np.array([.2126,.7152,.0722])
    def mean(region):
        return float(y[masks[region]].mean())
    dy,dx = np.gradient(gaussian_filter(y,1.1))
    return {
        "鼻区平均亮度": mean("field"),
        "鼻尖亮度 P95": float(np.percentile(y[masks["tip"]],95)),
        "画面左翼缘均值": mean("wing_l"),
        "画面右翼缘均值": mean("wing_r"),
        "双孔中心均值": mean("core"),
        "孔周梯度 P99": float(np.percentile(np.hypot(dx,dy)[masks["edge"]],99))
    }


def run(root, exe=AGE, render=False):
    root,exe = root.resolve(),exe.resolve()
    if render and (root/"lighting.json").exists():
        raise FileExistsError("Use --verify to audit the recorded lighting probes")
    engine = digest(exe)
    result = {}
    for key in CENTRES:
        baseline = root/"before"/key/"low.png"
        masks,anchor = regions(rgb(baseline))
        actor = result[key] = {}
        for direction in DIRECTIONS:
            values,records = {},{}
            for phase in PHASES:
                image,records[phase] = validate(root,key,phase,direction,exe,render)
                values[phase] = metrics(image,masks)
            require(all(records["before"][field]==records["after"][field]
                        for field in ("backend","adapter")),"Different lighting devices")
            rows = [dict(label=name,unit="级/像素" if "梯度" in name else "级 / 255",
                         before=value,after=values["after"][name])
                    for name,value in values["before"].items()]
            note = ("同一仰视 30° 机位，三档只改变主光方向。采样窗按 V2 原仰视图固定。"
                    "亮度为截图加权灰度，梯度反映局部明暗过渡。两版同时含几何和材质变化。")
            actor[direction] = dict(note=note,metrics=rows,records=records,
                                    source_sha256=digest(baseline),renderer_sha256=engine,anchor=anchor,
                                    sun=DIRECTIONS[direction])
            print(key,direction," | ".join(f"{m['before']:.2f} -> {m['after']:.2f}" for m in rows),flush=True)
        for phase in PHASES:
            require(len({item["records"][phase]["png_sha256"] for item in actor.values()})==3,
                    "No response to changed light directions")
    if render:
        write_json(root/"lighting.json",result)
    else:
        require(result==read_json(root/"lighting.json"),"Changed lighting evidence")
    return result


if __name__=="__main__":
    cli = ArgumentParser(description=__doc__)
    cli.add_argument("root",nargs="?",type=Path,default=WORK/"nose-v3")
    cli.add_argument("--exe",type=Path,default=AGE)
    cli.add_argument("--verify",action="store_true",help="Read-only audit of existing captures")
    args = cli.parse_args()
    run(args.root,args.exe,not args.verify)

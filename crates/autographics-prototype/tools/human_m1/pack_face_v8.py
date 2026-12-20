"""Package AGE Face V8 and optionally replay all 160 frames from the extracted ZIP."""
from argparse import ArgumentParser
from hashlib import sha256
from pathlib import Path
from subprocess import run
from tempfile import TemporaryDirectory
from zipfile import ZIP_DEFLATED, ZipFile, ZipInfo

from face_v8_review import LIGHT_FILES, LIGHT_MANIFEST, PEOPLE, PHASES, cases, evidence_paths, pages, read, scenarios
from face_v8_whole import ANGLES, SIDE
from pack_nose import EXE, digest


GUIDE = r"""# AGE Human · 面部 V8 复评

完整解压后打开 whole.html。页面离线运行，保留目录结构即可查看。

- 整脸页可切换 F1、M1、A、B、C 五组，点击图片联动放大，拖动平移，Esc 复位。测点开关显示五官位置、侧面轮廓或表情采样框。
- 中性正面、斜面和侧面并列显示 AI 灰模、AGE V7 和 AGE V8。A 借用 F1、B 和 C 借用 M1 底座作辅助对照，没有独立整脸参考。正面和斜面按投影脸宽计，侧面按头高计。误差变化取 V8 减 V7，负数表示减小。斜面受角度差异影响。
- 微笑、张口和眨眼只有两版实机帧。V7 在眨眼时刻仍为中性。表情幅度相对各自的中性帧计算。
- index.html、f1.html、m1.html 和 studies.html 提供鼻部参考与实机对照。motion.html 展示动作近景，lights.html 展示三种灯向，validation.html 提供分区验证。
- calibration.html 说明实扫与同次拍摄照片的相机标定验证。AI 参考图未经标定，五组投影比例误差不能解释为真人三维误差。

## Windows x64 实机回看

在解压目录打开 PowerShell，可把 f1 换成 m1，把 a 换成 b 或 c。用 Tab 切换镜头，Esc 退出。

    .\age-asset.exe view before/f1_whole.age3d.at
    .\age-asset.exe view after/f1_whole.age3d.at
    .\age-asset.exe view studies/detail/a_whole.age3d.at
    .\age-asset.exe view studies/param/a_whole.age3d.at
    .\age-asset.exe view before/f1.age3d.at
    .\age-asset.exe view after/f1.age3d.at
    .\age-asset.exe view motion/before/f1.age3d.at
    .\age-asset.exe view motion/after/f1.age3d.at

before 和 studies/detail 为 V7，after 和 studies/param 为 V8。整脸场景与同目录的原场景共用 GLB 和舞台。以下命令会在新目录复核一组整脸截图。

    .\age-asset.exe check after/f1_whole.age3d.at replay/f1 --baseline whole/after/f1 --ssaa 2

24 个场景可回放 160 帧，包括成人 48 帧、典型鼻型 36 帧、动作近景 16 帧和整脸 60 帧。12 张换光图通过独立清单核对 SHA-256，未计入实机回放。
report.json 记录验证结果和文件散列，whole.json 记录逐视图测量。原始扫描、原始照片、训练数据和试渲缓存未打包。来源与修改记录见 CREDITS.md。
"""


def replay_scenes():
    """The ten portrait rigs share each model's directory, but have separate baselines."""
    base = [(s,b,tuple(v)) for s,b,v in scenarios() if not b.startswith("whole/")]
    whole = [(f"{folder}/{key}_whole",f"whole/{phase}/{key}",tuple(ANGLES))
             for key,_,_,folders in cases() for phase,folder in zip(PHASES,folders)]
    if (len(base)!=14 or sum(len(v) for _,_,v in base)!=100 or len(whole)!=10
            or sum(len(v) for _,_,v in whole)!=60
            or len({s for s,_,_ in base+whole})!=24 or len({b for _,b,_ in base+whole})!=24):
        raise ValueError("Incomplete V8 replay plan")
    return base+whole


def check_capture(report, views, label):
    shots = report["shots"]
    if (not report["passed"] or sorted(s["name"] for s in shots)!=sorted(views)
            or any(s["file"]!=s["name"]+".png" or s["inspection"]["failures"] for s in shots)):
        raise ValueError(f"Incomplete AGE capture: {label}")
    if label.startswith("whole/"):
        if (report["size"]!=[SIDE,SIDE] or report["ssaa"]!=2
                or [s["name"] for s in shots]!=list(ANGLES)
                or any(abs(s["time"]-ANGLES[s["name"]][1])>2.e-6 for s in shots)):
            raise ValueError(f"Changed portrait rig: {label}")


def entries(root, exe):
    root = root.resolve()
    audit = read(root/"report.json")
    if (audit["version"]!=8 or audit["frame_count"]!=100 or audit["whole_frame_count"]!=60
            or audit["lighting_frame_count"]!=12 or audit["total_frames"]!=172):
        raise ValueError("Expected V8 report")
    frozen = audit["files_sha256"]
    files = {}

    def add(name, expected=None):
        path = exe if name=="age-asset.exe" else root/name
        if name in files or path.is_symlink() or not path.is_file() or not path.stat().st_size:
            raise ValueError(f"Duplicate or invalid file: {name}")
        if name!="age-asset.exe" and path.resolve().relative_to(root).as_posix()!=name:
            raise ValueError(f"Unexpected V8 output path: {name}")
        actual = digest(path)
        if expected is not None and actual!=expected:
            raise ValueError(f"Changed evidence: {name}")
        files[name] = path,actual

    def match(name, expected):
        if name not in files or files[name][1]!=expected:
            raise ValueError(f"Inconsistent evidence: {name}")

    add("age-asset.exe",audit["renderer_sha256"])
    add("report.json")
    add("CREDITS.md",frozen.get("CREDITS.md"))
    if (root/"NOTICES.md").is_file():
        add("NOTICES.md",frozen.get("NOTICES.md"))
    for name in evidence_paths():
        add(name,frozen[name])
    if "baseline.json" not in files:
        add("baseline.json",frozen["baseline.json"])
    for name,page in pages(root):
        add(name,frozen.get(name))
        if (root/name).read_text(encoding="utf8")!=page:
            raise ValueError(f"Stale review page: {name}")
    if "whole.html" not in files or "whole.json" not in files:
        raise ValueError("Missing V8 portrait review")

    lights = read(root/LIGHT_MANIFEST)
    match("age-asset.exe",lights["renderer_sha256"])
    if len(LIGHT_FILES)!=12 or set(lights["files"])!=set(LIGHT_FILES):
        raise ValueError("Expected 12 separate V8 relighting frames")
    validation = audit["validation"]
    light_audit = validation["lights"]
    match(LIGHT_MANIFEST,light_audit["manifest_sha256"])
    for name in LIGHT_FILES:
        match(name,lights["files"][name])
        match(name,light_audit["png_sha256"][name])
    portraits = read(root/"whole.json")
    match("refs/adult-face.png",portraits["reference_sha256"])
    if portraits["version"]!=8 or len(portraits["files_sha256"])!=60:
        raise ValueError("Expected 60 portrait frames")
    baseline = read(root/"baseline.json")
    for key,params,plate,folders in cases():
        control = read(root/params)
        if control["version"]!=8 or control["actor"]!=portraits["people"][key]["actor"]:
            raise ValueError(f"Unexpected V8 controls: {key}")
        section = "people" if key in PEOPLE else "studies"
        record = audit[section][key]
        match(params,record["control_sha256"])
        match(plate,record["reference_sha256"])
        match(plate,control["reference_sha256"])
        match(plate,baseline[key]["reference"])
        match("age-asset.exe",control["renderer_sha256"])
        match(f"{folders[0]}/{key}.glb",baseline[key]["model"])
        for phase,folder in zip(PHASES,folders):
            stem = f"{folder}/{key}"
            match(stem+".glb",control["source_sha256" if phase=="before" else "glb_sha256"])
            match(stem+".age3d.at",control["scene_sha256"])
            match(stem+"_whole.age3d.at",files[f"{folders[0]}/{key}_whole.age3d.at"][1])
            if key in PEOPLE:
                match(stem+"/reset.png",files[stem+"/face.png"][1])
                match("motion/"+stem+".glb",files[stem+".glb"][1])
                match("motion/"+stem+".age3d.at",files["motion/before/"+key+".age3d.at"][1])
    for stem,folder,views in replay_scenes():
        match(stem+".age3d.at",frozen[stem+".age3d.at"])
        match(stem.rsplit("/",1)[0]+"/stage.age3d.at",frozen["stage.age3d.at"])
        match(folder+"/report.json",frozen[folder+"/report.json"])
        check_capture(read(root/folder/"report.json"),views,folder)
        key = folder.rsplit("/",1)[1]
        section = folder.split("/")[0] if folder.count("/")==2 else "people"
        phase = "before" if folder.split("/")[-2] in ("before","detail") else "after"
        capture = validation[section][key][phase]
        inspection = capture.get("inspection",capture)
        if section=="whole":
            match(stem+".age3d.at",inspection["scene"])
        hashes = inspection["png" if section=="whole" else "png_sha256"]
        if set(hashes)!=set(views):
            raise ValueError(f"Unexpected validation views: {stem}")
        for view in views:
            name = f"{folder}/{view}.png"
            match(name,hashes[view])
            if folder.startswith("whole/"):
                match(name,portraits["files_sha256"][name])
            elif folder.startswith(("before/","studies/detail/")):
                match(name,baseline[key]["frames"][view])
            elif folder.startswith("motion/before/"):
                match(name,baseline[key]["motion"][view])
    return files


def replay(work, expected_exe):
    work = work.resolve()
    exe = work/"age-asset.exe"
    if digest(exe)!=expected_exe:
        raise ValueError("Changed packaged renderer")
    count = 0
    plan = replay_scenes()
    for stem,baseline,views in plan:
        out = work/"verification"/baseline
        recorded = read(work/baseline/"report.json")
        check_capture(recorded,views,baseline)
        run([exe,"check",stem+".age3d.at",out,"--baseline",baseline,"--ssaa",str(recorded["ssaa"])],
            cwd=work,check=True,capture_output=True)
        result = read(out/"report.json")
        check_capture(result,views,baseline)
        for frame in result["shots"]:
            if frame["inspection"]["baseline_mae"]!=0:
                raise ValueError(f"Replay pixel difference: {baseline}/{frame['name']}")
        count += len(views)
        print(stem,len(views),"verified",flush=True)
    if count!=160:
        raise ValueError("Incomplete V8 replay")
    print("Replayed",len(plan),"scenes,",count,"frames, maximum MAE 0.")


def package(root, exe, archive, check=False):
    files = entries(root,exe)
    guide = GUIDE.encode("utf8")
    with ZipFile(archive,"x") as out:
        for name in ("README.md",*files):
            data = guide if name=="README.md" else files[name][0].read_bytes()
            info = ZipInfo(name)
            info.create_system = 3
            info.external_attr = (0o100755 if name=="age-asset.exe" else 0o100644)<<16
            out.writestr(info,data,compress_type=ZIP_DEFLATED,compresslevel=5)
    with ZipFile(archive) as bundle:
        if bundle.namelist()!=["README.md",*files] or bundle.read("README.md")!=guide:
            raise ValueError("Unexpected ZIP paths or guide")
        for name,(_,expected) in files.items():
            if sha256(bundle.read(name)).hexdigest()!=expected:
                raise ValueError(f"Archived file changed: {name}")
        print(archive,len(files)+1,"verified files,",archive.stat().st_size,"bytes,",digest(archive),flush=True)
        print("Verified",len(LIGHT_FILES),"lighting hashes separately.")
        if check:
            with TemporaryDirectory() as temp:
                bundle.extractall(temp)
                replay(Path(temp),files["age-asset.exe"][1])


if __name__=="__main__":
    cli = ArgumentParser(description=__doc__)
    cli.add_argument("root",type=Path)
    cli.add_argument("archive",type=Path,help="Path to a new ZIP archive")
    cli.add_argument("--exe",type=Path,default=EXE)
    cli.add_argument("--replay",action="store_true",help="Verify all 160 AGE frames after extraction")
    args = cli.parse_args()
    package(args.root,args.exe,args.archive,args.replay)

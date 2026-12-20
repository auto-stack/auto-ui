"""Create the offline AGE Face V6 review ZIP and optionally replay the 14 scenes."""
from argparse import ArgumentParser
from hashlib import sha256
from pathlib import Path
from subprocess import run
from tempfile import TemporaryDirectory
from zipfile import ZIP_DEFLATED, ZipFile, ZipInfo

from face_v6_review import FRAMES, PEOPLE, PHASES, cases, evidence_paths, pages, read, scenarios
from pack_nose import EXE, digest


GUIDE = r"""# AGE Human · 面部 V6 复评

完整解压后打开 index.html。左列为原 AI 参考，中列为 AGE V5，右列为 AGE V6。
点击图片可放大，滚轮缩放、拖动平移、左右键换镜头。不可测的角度保留目视对照。
f1.html 和 m1.html 是成人六视图，studies.html 是 A、B、C 三组鼻型。
motion.html 展示中性、表情、张口和转头张口的配对实机近景，未提供对应的 AI 动作参考。
成人 48 帧、精细鼻型 36 帧、动作近景 16 帧，合计 100 帧。独立验证见 validation.html。

## Windows x64 实机回看

在解压目录打开 PowerShell。可把 f1 换为 m1，把 a 换为 b 或 c。用 Tab 切换镜头，Esc 退出。

    .\age-asset.exe view before/f1.age3d.at
    .\age-asset.exe view after/f1.age3d.at
    .\age-asset.exe view motion/before/f1.age3d.at
    .\age-asset.exe view motion/after/f1.age3d.at
    .\age-asset.exe view studies/detail/a.age3d.at
    .\age-asset.exe view studies/param/a.age3d.at

before 和 studies/detail 为 V5，after 和 studies/param 为 V6。请保留场景、GLB、舞台文件的相对位置。
report.json 记录检查结果，shape.json 为形状数据，midface.json 为面部轮廓对比，validation.json 为验证摘要。
原始扫描、训练数据、中间遮罩和试渲缓存未打包。来源与修改记录见 CREDITS.md。
"""


def entries(root, exe):
    root = root.resolve()
    audit = read(root/"report.json")
    files = {}

    def add(name, expected=None):
        path = exe if name=="age-asset.exe" else root/name
        if name in files or path.is_symlink() or not path.is_file() or not path.stat().st_size:
            raise ValueError(f"Duplicate or invalid file: {name}")
        if name!="age-asset.exe" and not path.resolve().is_relative_to(root):
            raise ValueError(f"Outside V6 output: {name}")
        actual = digest(path)
        if expected is not None and actual!=expected:
            raise ValueError(f"Changed evidence: {name}")
        files[name] = path, actual

    def match(name, expected):
        if files[name][1]!=expected:
            raise ValueError(f"Inconsistent evidence: {name}")

    add("age-asset.exe",audit["renderer_sha256"])
    add("report.json")
    add("CREDITS.md")
    if (root/"NOTICES.md").is_file():
        add("NOTICES.md")
    for name in evidence_paths():
        add(name,audit["files_sha256"][name])
    for name,page in pages(root):
        add(name)
        if (root/name).read_text(encoding="utf8")!=page:
            raise ValueError(f"Stale review page: {name}")
    for key,params,plate,folders in cases():
        section = "people" if key in PEOPLE else "studies"
        control = read(root/params)
        match(params,audit[section][key]["control_sha256"])
        match(plate,control["reference_sha256"])
        match(plate,audit[section][key]["reference_sha256"])
        match("age-asset.exe",control["renderer_sha256"])
        for phase,folder in zip(PHASES,folders):
            stem = folder+"/"+key
            match(stem+".glb",control["source_sha256" if phase=="before" else "glb_sha256"])
            match(stem+".age3d.at",control["scene_sha256"])
            if key in PEOPLE:
                match(stem+"/reset.png",files[stem+"/face.png"][1])
                match("motion/"+stem+".glb",files[stem+".glb"][1])
                match("motion/"+stem+".age3d.at",files["motion/before/"+key+".age3d.at"][1])
    for stem,_,views in scenarios():
        folder,key = stem.rsplit("/",1)
        section = stem.split("/")[0] if "/" in folder else "people"
        phase = "before" if folder.endswith(("before","detail")) else "after"
        match(folder+"/stage.age3d.at",audit["files_sha256"]["stage.age3d.at"])
        capture = audit["validation"][section][key][phase]
        hashes = capture.get("inspection",capture)["png_sha256"]
        report = read(root/stem/"report.json")
        if (not report["passed"] or sorted(hashes)!=sorted(views)
                or sorted(s["name"] for s in report["shots"])!=sorted(views)
                or any(s["file"]!=s["name"]+".png" or s["inspection"]["failures"] for s in report["shots"])):
            raise ValueError(f"Incomplete AGE capture: {stem}")
        for name in views:
            match(f"{stem}/{name}.png",hashes[name])
    return files


def replay(work, expected_exe):
    exe = work/"age-asset.exe"
    if digest(exe)!=expected_exe:
        raise ValueError("Changed packaged renderer")
    count = 0
    for stem,baseline,views in scenarios():
        out = work/"verification"/stem
        ssaa = read(work/baseline/"report.json")["ssaa"]
        run([exe,"check",stem+".age3d.at",out,"--baseline",baseline,"--ssaa",str(ssaa)],
            cwd=work,check=True,capture_output=True)
        result = read(out/"report.json")
        if not result["passed"] or sorted(s["name"] for s in result["shots"])!=sorted(views):
            raise ValueError(f"Incomplete replay: {stem}")
        for frame in result["shots"]:
            if frame["inspection"]["baseline_mae"]!=0:
                raise ValueError(f"Replay pixel difference: {stem}/{frame['name']}")
        count += len(views)
        print(stem,len(views),"verified",flush=True)
    if count!=sum(FRAMES.values()):
        raise ValueError("Incomplete V6 replay")
    print("Replayed",count,"frames, maximum MAE 0")


def package(root, exe, archive, check=False):
    root = root.resolve()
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
        if check:
            with TemporaryDirectory(dir=root) as temp:
                bundle.extractall(temp)
                replay(Path(temp),files["age-asset.exe"][1])


if __name__=="__main__":
    cli = ArgumentParser(description=__doc__)
    cli.add_argument("root",type=Path)
    cli.add_argument("archive",type=Path,help="Path to a new ZIP archive")
    cli.add_argument("--exe",type=Path,default=EXE)
    cli.add_argument("--replay",action="store_true",help="Verify all 100 frames from the extracted ZIP")
    args = cli.parse_args()
    package(args.root,args.exe,args.archive,args.replay)

"""Write and verify an explicit, offline AGE M1 nose review ZIP."""
import argparse
from hashlib import sha256
import json
from pathlib import Path
from zipfile import ZIP_DEFLATED, ZipFile

from nose_review import EXTRA, PEOPLE, PHASES, SUPPLEMENTS, VIEWS, ablation, manifest

EXE = Path(__file__).resolve().parents[2] / "target/release/age-asset.exe"
SHOTS = (*VIEWS, *EXTRA)
GUIDE = """# AGE 鼻部多视角复评

完整解压后打开 index.html。网页可离线使用。F1 和 M1 对应女性及男性成年合成样本。
可选男女同镜头、逐镜对照或完整面部与动作回看。点击大图后用滚轮缩放，拖动平移，
左右键换镜头，Esc 关闭。f1.html 和 m1.html 分别列出一个人物的六组参考与实机对照。

refs 是 AI 生成的视觉参考，网页直接对原图取景。before 和 after 分别是调整前后
的 AGE 实机结果。请分项看测量方式、单位和差异。不可测的指标不能按零误差处理。
深色区域和轮廓的投影变化会受光照影响，不能据此推断鼻腔结构或真实毫米数。

## Windows x64 实机查看

在解压后的根目录打开 PowerShell，可分别运行以下命令。

    .\\age-asset.exe view before/f1.age3d.at
    .\\age-asset.exe view after/f1.age3d.at
    .\\age-asset.exe view before/m1.age3d.at
    .\\age-asset.exe view after/m1.age3d.at

Tab 切换镜头，左键拖动旋转，滚轮缩放，空格暂停，Esc 退出。
两版使用相同的场景和镜头。每个场景引用所在目录的 GLB 和 stage.age3d.at，
请保留解压后的目录结构。controls 中的参数仅用于说明调整，不能直接作为场景打开。

根目录 report.json 记录测量，个人截图目录中的 report.json 记录渲染检查。
原始报告提及的中间遮罩、试验输出与制作环境不随包分发。
本包供本机复评。模型、版本和署名见 CREDITS.md。
"""


def digest(path):
    return sha256(path.read_bytes()).hexdigest()


def guide_bytes(root, files):
    version = json.loads((root / "report.json").read_text(encoding="utf-8-sig")).get("version", 1)
    text = GUIDE
    if version == 2:
        text = text.replace("# AGE 鼻部多视角复评", "# AGE 鼻部多视角复评 · V1 与 V2")
        text = text.replace("before 和 after 分别是调整前后", "before 和 after 分别是鼻部 V1 与 V2")
        text += """
## 如何解读本轮结果

点击“三栏对照”同时查看 AI 参考和两版实机，也可以只看实机或切换为单栏。
报告中的 before 是上一轮的调整结果 V1，after 是本轮 V2。
两版的三项比例平均绝对差按原口径对照，新增的 CURVE 误差单独显示。
最低稳定度偏低的结果只供参考。空缺表示没有对应读数，请勿用零代替。
打开 scan.html 可以对照保持其余参数一致、只切换扫描迁移的八组实拍图。
本包不含源扫描、注册中间网格或候选模型。
"""
    for name, label in SUPPLEMENTS.items():
        if name in files:
            text += f"\n{label}见 {name}。\n"
    return text.encode("utf-8")


def entries(root, exe):
    """Resolve only known deliverables, independent of paths inside the reports."""
    metadata = manifest(root)
    files = {}

    def add(name, path=None):
        path = root / name if path is None else path
        if (not path.is_file() or path.is_symlink() or path.stat().st_size == 0
                or (name != "age-asset.exe" and not path.resolve().is_relative_to(root))):
            raise ValueError(f"Expected a regular file: {path}")
        if name in files:
            raise ValueError(f"Duplicate archive path: {name}")
        files[name] = path, digest(path)

    add("age-asset.exe", exe)
    for name in ("index.html", "report.json", "CREDITS.md"):
        add(name)
    for name in metadata["supplements"]:
        add(name)
    if metadata["version"] == 2:
        if (root/"scan.html").read_text(encoding="utf8") != ablation(root):
            raise ValueError("Changed ablation evidence")
        add("scan.html")
        for key in PEOPLE:
            for view in ("front","profile","low","base"):
                add(f"trials/{key}/without_scan/{key}/{view}.png")
    for key in PEOPLE:
        add(key + ".html")
        add(f"refs/{key}.png")
        add(f"controls/{key}.at")
    for phase in PHASES:
        add(f"{phase}/stage.age3d.at")
        for key in PEOPLE:
            prefix = f"{phase}/{key}"
            add(prefix + ".age3d.at")
            add(prefix + ".glb")
            add(prefix + "/report.json")
            report = json.loads((root / prefix / "report.json").read_text(encoding="utf-8-sig"))
            if report["passed"] is not True or tuple(s["name"] for s in report["shots"]) != SHOTS:
                raise ValueError(f"Missing or failed AGE checks: {prefix}")
            for shot in report["shots"]:
                if (shot["file"] != shot["name"] + ".png" or shot["subjects"].get(key, 0) <= 0
                        or shot["inspection"]["failures"]):
                    raise ValueError(f"Invalid AGE shot in {prefix}: {shot['name']}")
                add(f"{prefix}/{shot['name']}.png")
            if files[prefix + "/face.png"][1] != files[prefix + "/reset.png"][1]:
                raise ValueError(f"Neutral reset drift: {prefix}")
    for scene in ("stage", *PEOPLE):
        if files[f"before/{scene}.age3d.at"][1] != files[f"after/{scene}.age3d.at"][1]:
            raise ValueError(f"Paired AGE scenes differ: {scene}")
    audit=json.loads((root/"report.json").read_text(encoding="utf-8-sig"))
    if metadata["version"] == 2 and (not SUPPLEMENTS.keys() <= files.keys()
                                    or files["transfer.json"][1] != audit["transfer_sha256"]):
        raise ValueError("Missing notices or changed transfer report")
    for key in PEOPLE:
        info=audit["people"][key]
        control=json.loads((root/f"controls/{key}.at").read_text(encoding="utf8"))
        expected={"age-asset.exe":control["renderer_sha256"], f"refs/{key}.png":info["reference_sha256"],
                  f"controls/{key}.at":info["control_sha256"],f"before/{key}.glb":control["source_sha256"],
                  f"after/{key}.glb":control["glb_sha256"],f"after/{key}.age3d.at":control["scene_sha256"]}
        for phase in PHASES:
            inspection=audit["validation"]["people"][key][phase]["inspection"]
            expected.update({f"{phase}/{key}/{v}.png":h for v,h in inspection["png_sha256"].items()})
        if any(files[name][1]!=sha for name,sha in expected.items()):
            raise ValueError("Changed evidence for "+key)
    return files


def package(root, exe, archive):
    files = entries(root.resolve(), exe)
    guide = guide_bytes(root, files)
    with ZipFile(archive, "x", compression=ZIP_DEFLATED, compresslevel=5) as out:
        out.writestr("README.md", guide)
        for name, (path, _) in files.items():
            out.write(path, name)
    with ZipFile(archive) as check:
        if check.namelist() != ["README.md", *files] or check.read("README.md") != guide:
            raise ValueError("Unexpected ZIP paths or guide")
        for name, (_, expected) in files.items():
            if sha256(check.read(name)).hexdigest() != expected:
                raise ValueError(f"Archived file mismatch: {name}")
    print(archive, len(files) + 1, "verified files,", archive.stat().st_size, "bytes,", digest(archive))


if __name__ == "__main__":
    parser = argparse.ArgumentParser(description=__doc__)
    parser.add_argument("root", type=Path)
    parser.add_argument("archive", type=Path, help="Path to a new ZIP archive")
    parser.add_argument("--exe", type=Path, default=EXE)
    args = parser.parse_args()
    package(args.root, args.exe, args.archive)

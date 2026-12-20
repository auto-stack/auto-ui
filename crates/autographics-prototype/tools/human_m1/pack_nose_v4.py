"""Create a reproducible V4 review ZIP and optionally replay its 124 AGE frames."""
from nose_v4_evidence import additional, VIEWS4
from argparse import ArgumentParser
from hashlib import sha256
from pathlib import Path
from subprocess import run
from tempfile import TemporaryDirectory
from zipfile import ZIP_DEFLATED, ZipFile, ZipInfo

from nose_v4_review import (DOWNLOADS, EXTRA, LIGHTS, PEOPLE, PHASES, STUDIES, VARIANTS,
                            VIEWS, pages, read, size)
from pack_nose import EXE, digest


GUIDE = r"""# AGE Human · 鼻部 V4 复评

完整解压后打开 index.html。逐镜对照原 AI 图集、AGE V3 和 AGE V4。
f1.html 与 m1.html 为单人六视图。点图放大，滚轮缩放，拖动平移，左右键换镜头。
studies.html 展示 A、B、C 三例精细鼻型，点“六视图”查看整组对照。
lights.html 可同屏对照左侧光、右侧光、顶光及逆光，或点选单一光向。
页面直接显示 AGE 原始截图，AI 参考按图集区域显示。空项表示未提供或不可测。

## Windows x64 实机回看

在解压目录中打开 PowerShell。以下示例可分别打开两代角色、精细鼻型和光照场景。

    .\age-asset.exe view before/f1.age3d.at
    .\age-asset.exe view after/f1.age3d.at
    .\age-asset.exe view studies/detail/a.age3d.at
    .\age-asset.exe view studies/param/a.age3d.at
    .\age-asset.exe view after/f1-back.age3d.at

可将 f1 换为 m1，或将 a 换为 b、c。Tab 切换多镜头，Esc 退出。
before 与 after 分别是 V3、V4。精细鼻型沿用旧目录名，detail 为精细 V3，
param 为精细 V4。灯光场景复用本体 GLB，后缀为 left、right、top、back。
预览包含 48 帧角色镜头、36 帧精细鼻型和 16 帧灯光检查。
另有 evidence.html 的 16 帧材质和几何对照、8 帧照片拟合，均可用 AGE 回放。

report.json 为测量报告，calibration.json 和 shape.json 分别记录标定和造型数据。
controls 下的 .at 为离线生产参数。模型与参考素材来源见 CREDITS.md。
"""


def scenarios():
    """Return (scene stem, baseline directory, expected shot names)."""
    for phase in PHASES:
        for key in PEOPLE:
            yield f"{phase}/{key}", f"{phase}/{key}", VIEWS | EXTRA
            for light in LIGHTS:
                yield f"{phase}/{key}-{light}", f"lights/{phase}/{key}", [light]
    for variant in VARIANTS:
        for key in STUDIES:
            stem = f"studies/{variant}/{key}"
            yield stem, stem, VIEWS
    for folder,key in additional():
        stem = f"{folder}/{key}"
        yield stem, stem, VIEWS4


def entries(root, exe):
    """All package paths are local constants, independent of report values."""
    root = root.resolve()
    audit = read(root/"report.json")
    if audit["version"] != 4:
        raise ValueError("Expected V4 report")
    evidence = audit["files_sha256"]
    files = {}

    def add(name, src=None):
        src = src or name
        path = exe if name == "age-asset.exe" else root/src
        if not path.is_file() or path.is_symlink() or not path.stat().st_size:
            raise ValueError(f"Missing regular file: {path}")
        if name != "age-asset.exe" and not path.resolve().is_relative_to(root):
            raise ValueError(f"Outside study folder: {path}")
        if name in files:
            raise ValueError(f"Duplicate archive path: {name}")
        actual = digest(path)
        if src in evidence and evidence[src] != actual:
            raise ValueError(f"Changed evidence: {src}")
        if path.suffix in (".png", ".glb") and src not in evidence:
            raise ValueError(f"Missing digest: {src}")
        files[name] = path, actual

    def match(name, expected):
        if files[name][1] != expected:
            raise ValueError(f"Unexpected digest: {name}")

    def paired(a, b):
        match(a, files[b][1])

    add("age-asset.exe")
    add("report.json")
    add("CREDITS.md")
    if (root/"NOTICES.md").is_file():
        add("NOTICES.md")
    for name in DOWNLOADS:
        add(name)
        read(root/name)
    for name, html in pages(root):
        add(name)
        if (root/name).read_text(encoding="utf8") != html:
            raise ValueError(f"Review page is stale: {name}")

    def capture(folder, key, views):
        prefix = f"{folder}/{key}"
        for suffix in (".age3d.at", ".glb", "/report.json"):
            add(prefix+suffix)
        report = read(root/prefix/"report.json")
        shots = report["shots"]
        if report["passed"] is not True or sorted(s["name"] for s in shots) != sorted(views):
            raise ValueError(f"Missing or failed shots: {prefix}")
        for shot in shots:
            view = shot["name"]
            if (shot["file"] != view+".png" or shot["inspection"]["failures"]
                    or (shot.get("subjects") and not any(shot["subjects"].values()))):
                raise ValueError(f"Bad render: {prefix}/{view}")
            add(f"{prefix}/{view}.png")
            if list(size(root/prefix/(view+".png"))) != report["size"]:
                raise ValueError(f"Capture data mismatch: {prefix}/{view}")

    for folder in (*PHASES, *(f"studies/{variant}" for variant in VARIANTS)):
        add(folder+"/stage.age3d.at")
    paired("before/stage.age3d.at", "after/stage.age3d.at")
    paired("studies/detail/stage.age3d.at", "studies/param/stage.age3d.at")

    for key in PEOPLE:
        plate, params = f"refs/{key}.png", f"controls/{key}.at"
        add(plate)
        add(params)
        actor = audit["people"][key]
        control = read(root/params)
        match(plate, actor["reference_sha256"])
        match(params, actor["control_sha256"])
        match("age-asset.exe", control["renderer_sha256"])
        for phase in PHASES:
            capture(phase, key, VIEWS | EXTRA)
            prefix = f"{phase}/{key}"
            match(prefix+".glb", control["source_sha256" if phase=="before" else "glb_sha256"])
            match(prefix+".age3d.at", control["scene_sha256"])
            paired(prefix+"/face.png", prefix+"/reset.png")
            inspection = audit["validation"]["people"][key][phase]["inspection"]
            for view in VIEWS | EXTRA:
                match(f"{prefix}/{view}.png", inspection["png_sha256"][view])
            # Relocate only the Atom recipe. Each light uses the same model
            # and stage bytes beside it, without duplicating the GLB.
            source = root/"lights"/phase/key
            for filename in (key+".glb", "stage.age3d.at"):
                match(f"{phase}/{filename}", digest(source/filename))
            for direction in LIGHTS:
                add(f"lights/{phase}/{key}/{direction}.png")
                add(f"{prefix}-{direction}.age3d.at", f"lights/{phase}/{key}/{direction}.age3d.at")
        for direction in LIGHTS:
            paired(f"before/{key}-{direction}.age3d.at", f"after/{key}-{direction}.age3d.at")

    for key in STUDIES:
        add(f"studies/{key}.png")
        control = f"studies/{key}.at"
        if (root/control).is_file() or control in evidence:
            add(control)
        for variant in VARIANTS:
            capture(f"studies/{variant}", key, VIEWS)
    for folder,key in additional():
        add(folder+"/stage.age3d.at")
        capture(folder,key,VIEWS4)
    return files


def replay(work, exe_digest):
    exe = work/"age-asset.exe"
    if digest(exe) != exe_digest:
        raise ValueError("Unexpected renderer")
    frames = 0
    for scene, baseline, views in scenarios():
        out = work/"verification"/scene
        settings = work/baseline/"report.json"
        ssaa = read(settings)["ssaa"] if settings.is_file() else 2
        result = run([exe, "check", scene+".age3d.at", out, "--baseline", baseline,
                      "--ssaa", str(ssaa)], cwd=work, capture_output=True)
        if result.returncode:
            raise RuntimeError(f"AGE replay failed: {scene} {result.stderr[-500:]!r}")
        report = read(out/"report.json")
        if not report["passed"] or sorted(s["name"] for s in report["shots"]) != sorted(views):
            raise ValueError(f"Incomplete replay: {scene}")
        for shot in report["shots"]:
            mae = shot["inspection"]["baseline_mae"]
            if mae != 0:
                raise ValueError(f"Pixel difference: {scene}/{shot['name']} MAE={mae}")
            frames += 1
        print(scene, "verified", len(views), flush=True)
    if frames != 124:
        raise ValueError(f"Expected 124 frames, got {frames}")
    print("Replayed", frames, "frames, maximum MAE 0")


def package(root, exe, archive, check=False):
    root = root.resolve()
    files = entries(root, exe)
    guide = GUIDE.encode("utf8")
    # ZIP entries use fixed timestamps, permissions and ordering. Two packages
    # with identical input bytes remain identical even after files are copied.
    with ZipFile(archive, "x") as out:
        def emit(name, data):
            item = ZipInfo(name)
            item.create_system = 3
            item.external_attr = (0o100755 if name == "age-asset.exe" else 0o100644) << 16
            out.writestr(item, data, compress_type=ZIP_DEFLATED, compresslevel=5)
        emit("README.md", guide)
        for name, (path, _) in files.items():
            emit(name, path.read_bytes())
    with ZipFile(archive) as bundle:
        if bundle.namelist() != ["README.md", *files] or bundle.read("README.md") != guide:
            raise ValueError("Unexpected ZIP paths or guide")
        for name, (_, expected) in files.items():
            if sha256(bundle.read(name)).hexdigest() != expected:
                raise ValueError(f"Archived file mismatch: {name}")
        print(archive, len(files)+1, "verified files,", archive.stat().st_size,
              "bytes,", digest(archive), flush=True)
        if check:
            with TemporaryDirectory(dir=root) as temp:
                bundle.extractall(temp)
                replay(Path(temp), files["age-asset.exe"][1])


if __name__ == "__main__":
    cli = ArgumentParser(description=__doc__)
    cli.add_argument("root", type=Path)
    cli.add_argument("archive", type=Path, help="Path to a new ZIP archive")
    cli.add_argument("--exe", type=Path, default=EXE)
    cli.add_argument("--replay", action="store_true", help="Verify all 124 frames with the packaged AGE")
    args = cli.parse_args()
    package(args.root, args.exe, args.archive, args.replay)

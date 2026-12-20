"""Build and audit the offline V3 ZIP. The source scans and trial models stay outside it."""
from argparse import ArgumentParser
from hashlib import sha256
from pathlib import Path
from subprocess import run
from tempfile import TemporaryDirectory
from zipfile import ZIP_DEFLATED, ZipFile

from nose_v3_review import EXTRA, LIGHTS, PEOPLE, PHASES, STUDIES, VARIANTS, VIEWS, pages, read
from pack_nose import EXE, digest


GUIDE = r"""# AGE Human · 鼻部 V3 复评

完整解压后打开 index.html，可离线查看 F1 与 M1 的原 AI 参考、V2 和 V3。
f1.html、m1.html 为六视图总览。点图放大，滚轮缩放，拖动平移，左右键换镜头。
studies.html 对照 A、B、C 的多视图、精细模型与参数模型，点击“六视图”看完整图集。
lights.html 在同一人物上对照不同光向下的高光、孔内阴影与鼻翼下缘。

每列实机图保留 AGE 原始像素，AI 参考在页面中按原图区域显示。
二维投影和孔内暗区受视角、光照与阈值影响。三维差异的基准是重建模型，
AI 参考没有提供实测深度。空项表示未提供或不可测。

## Windows x64 实机回看

在解压目录中打开 PowerShell。下列命令分别打开两代角色、精细和参数模型以及光照场景。

    .\age-asset.exe view before/f1.age3d.at
    .\age-asset.exe view after/m1.age3d.at
    .\age-asset.exe view studies/detail/a.age3d.at
    .\age-asset.exe view studies/param/a.age3d.at
    .\age-asset.exe view after/f1-left.age3d.at

可将 f1、m1 互换，或将 a 换为 b、c。光照场景在 before 与 after 下复用同目录 GLB，
场景名后缀为 left、right、top，原始截图放在 lights 下。Tab 切换多镜头，Esc 退出。

根目录 report.json 是汇总测量，截图目录中的 report.json 是 AGE 渲染记录。
controls 下的 .at 记录离线生产参数。studies 下各鼻型的 .at 包含参数近似结果。
basis 中的 JSON 记录供体与统计数据。试解、遮罩、训练矩阵和原始扫描不随复评包分发。
本包供本机复评。来源和修改记录见 CREDITS.md。
"""


def entries(root, exe):
    """Use a fixed allowlist. Nothing in a report may supply an archive path."""
    files = {}

    def add(name, src=None):
        path = root/(src or name) if name != "age-asset.exe" else exe
        if not path.is_file() or path.is_symlink() or not path.stat().st_size:
            raise ValueError(f"Missing regular file: {path}")
        if name != "age-asset.exe" and not path.resolve().is_relative_to(root):
            raise ValueError(f"Outside study folder: {path}")
        if name in files:
            raise ValueError(f"Duplicate archive path: {name}")
        files[name] = path, digest(path)

    def match(name, expected):
        if files[name][1] != expected:
            raise ValueError(f"Changed evidence: {name}")

    def paired(a, b):
        match(a, files[b][1])

    add("age-asset.exe")
    add("report.json")
    add("CREDITS.md")
    if (root/"NOTICES.md").is_file():
        add("NOTICES.md")
    for name, html in pages(root):
        add(name)
        if (root/name).read_text(encoding="utf8") != html:
            raise ValueError(f"Review page is stale: {name}")
    audit = read(root/"report.json")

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

    for folder in (*PHASES, *(f"studies/{variant}" for variant in VARIANTS)):
        add(folder+"/stage.age3d.at")
    paired("before/stage.age3d.at", "after/stage.age3d.at")
    paired("studies/detail/stage.age3d.at", "studies/param/stage.age3d.at")

    for key in PEOPLE:
        plate = f"refs/{key}.png"
        params = f"controls/{key}.at"
        add(plate)
        add(params)
        add(f"basis/{key}.json")
        actor = audit["people"][key]
        control = read(root/params)
        match(plate, actor["reference_sha256"])
        match(params, actor["control_sha256"])
        match(f"basis/{key}.json", actor["basis_metadata_sha256"])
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
            # Place the unmodified directional scenes beside their identical
            # model/stage. This keeps them playable without extra GLB copies.
            source = root/"lights"/phase/key
            for filename in (key+".glb", "stage.age3d.at"):
                match(f"{phase}/{filename}", digest(source/filename))
            for direction in LIGHTS:
                add(f"lights/{phase}/{key}/{direction}.png")
                add(f"{prefix}-{direction}.age3d.at",
                    f"lights/{phase}/{key}/{direction}.age3d.at")
        for direction in LIGHTS:
            paired(f"before/{key}-{direction}.age3d.at", f"after/{key}-{direction}.age3d.at")

    for key in STUDIES:
        add(f"studies/{key}.png")
        add(f"studies/{key}.at")
        for variant in VARIANTS:
            capture(f"studies/{variant}", key, VIEWS)
    for name, (path, actual) in files.items():
        if path.suffix not in (".png", ".at", ".glb", ".json") or name == "report.json":
            continue
        if audit["files_sha256"][path.relative_to(root).as_posix()] != actual:
            raise ValueError(f"Changed V3 evidence: {name}")
    return files


def scenarios():
    for phase in PHASES:
        for key in PEOPLE:
            yield f"{phase}/{key}", f"{phase}/{key}", VIEWS | EXTRA
            for light in LIGHTS:
                yield f"{phase}/{key}-{light}", f"lights/{phase}/{key}", [light]
    for variant in VARIANTS:
        for key in STUDIES:
            name = f"studies/{variant}/{key}"
            yield name, name, VIEWS


def replay(work, exe_digest):
    """Replay only the just-created archive, using the pinned AGE executable."""
    exe = work/"age-asset.exe"
    if digest(exe) != exe_digest:
        raise ValueError("Unexpected renderer")
    scores = []
    for scene, baseline, views in scenarios():
        out = work/"verification"/scene
        result = run([exe, "check", scene+".age3d.at", out, "--baseline", baseline,
                      "--ssaa", "2"], cwd=work, capture_output=True)
        if result.returncode:
            raise RuntimeError(f"AGE replay failed: {scene} {result.stderr[-500:]!r}")
        report = read(out/"report.json")
        if not report["passed"] or sorted(s["name"] for s in report["shots"]) != sorted(views):
            raise ValueError(f"Incomplete replay: {scene}")
        for shot in report["shots"]:
            mae = shot["inspection"]["baseline_mae"]
            if mae != 0:
                raise ValueError(f"Pixel difference: {scene}/{shot['name']} MAE={mae}")
            scores.append(mae)
        print(scene, "verified", len(views), flush=True)
    print("Replayed", len(scores), "frames, maximum MAE", max(scores))


def package(root, exe, archive, check=False):
    root = root.resolve()
    files = entries(root, exe)
    guide = GUIDE.encode("utf8")
    with ZipFile(archive, "x", compression=ZIP_DEFLATED, compresslevel=5) as out:
        out.writestr("README.md", guide)
        for name, (path, _) in files.items():
            out.write(path, name)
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
    cli.add_argument("--replay", action="store_true", help="Render all scenes from the new ZIP and check for exact pixel matches")
    args = cli.parse_args()
    package(args.root, args.exe, args.archive, args.replay)

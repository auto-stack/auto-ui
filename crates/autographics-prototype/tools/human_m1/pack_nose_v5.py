"""Deterministic ZIP for the V5 review, with optional replay of all ten scenes."""
from argparse import ArgumentParser
from hashlib import sha256
from pathlib import Path
from subprocess import run
from tempfile import TemporaryDirectory
from zipfile import ZIP_DEFLATED, ZipFile, ZipInfo

from nose_v5_review import FRAMES, PEOPLE, PHASES, cases, evidence_paths, pages, read, scenarios
from pack_nose import EXE, digest


GUIDE = r"""# AGE Human · 鼻部 V5 复评

完整解压后打开 index.html。原 AI 参考、AGE V4、AGE V5 依次并排展示。
点击图像可放大，滚轮缩放、拖动平移、左右键换镜头。空项表示未提供或不可测。
f1.html 和 m1.html 展示两名成人的六视图，studies.html 对照 A、B、C 三例精细鼻型。
角色和动作共 48 帧，精细鼻型共 36 帧。网页可离线打开。
sections.html 查看实际网格剖面，validation.html 查看独立样本误差和退步项。

## Windows x64 实机回看

在解压目录中打开 PowerShell，按需打开以下场景。可把 f1 换为 m1，把 a 换为 b 或 c。
使用 Tab 切换镜头，Esc 退出。

    .\age-asset.exe view before/f1.age3d.at
    .\age-asset.exe view after/f1.age3d.at
    .\age-asset.exe view studies/detail/a.age3d.at
    .\age-asset.exe view studies/param/a.age3d.at

before 和 studies/detail 是 V4，after 和 studies/param 是 V5。请保留各目录内的模型、
场景和舞台文件。controls 中的参数用于离线制作。原始扫描、训练数据和试渲缓存未打包。
report.json 为测量报告，shape.json 为形状记录，holdout.json 为留出验证。
来源与修改记录见 CREDITS.md。
"""


def entries(root, exe):
    root = root.resolve()
    audit = read(root/"report.json")
    files = {}

    def add(name, expected=None):
        path = exe if name == "age-asset.exe" else root/name
        if not path.is_file() or path.is_symlink() or not path.stat().st_size:
            raise ValueError(f"Missing regular file: {path}")
        if name != "age-asset.exe" and not path.resolve().is_relative_to(root):
            raise ValueError(f"Outside review root: {path}")
        if name in files:
            raise ValueError(f"Duplicate path: {name}")
        actual = digest(path)
        if expected is not None and expected != actual:
            raise ValueError(f"Changed evidence: {name}")
        files[name] = path, actual

    def match(name, expected):
        if files[name][1] != expected:
            raise ValueError(f"Hash mismatch: {name}")

    add("age-asset.exe", audit["renderer_sha256"])
    add("report.json")
    add("CREDITS.md")
    if (root/"NOTICES.md").is_file():
        add("NOTICES.md")
    for name in evidence_paths():
        add(name, audit["files_sha256"][name])
    for name, page in pages(root):
        add(name)
        if (root/name).read_text(encoding="utf8") != page:
            raise ValueError(f"Stale review page: {name}")
    for key, params, plate, folders in cases():
        section = "people" if key in PEOPLE else "studies"
        case = audit[section][key]
        control = read(root/params)
        match(params, case["control_sha256"])
        match(plate, case["reference_sha256"])
        match(plate, control["reference_sha256"])
        match("age-asset.exe", control["renderer_sha256"])
        match(folders[0]+"/stage.age3d.at", files[folders[1]+"/stage.age3d.at"][1])
        for phase, folder in zip(PHASES, folders):
            stem = f"{folder}/{key}"
            match(stem+".glb", control["source_sha256" if phase=="before" else "glb_sha256"])
            match(stem+".age3d.at", control["scene_sha256"])
            record = audit["validation"][section][key][phase]
            if key in PEOPLE:
                match(stem+"/face.png", files[stem+"/reset.png"][1])
                record = record["inspection"]
            for shot, expected in record["png_sha256"].items():
                match(f"{stem}/{shot}.png", expected)
    for stem, _, views in scenarios():
        result = read(root/stem/"report.json")
        if (result["passed"] is not True or sorted(s["name"] for s in result["shots"]) != sorted(views)
                or any(s["file"] != s["name"]+".png" or s["inspection"]["failures"] for s in result["shots"])):
            raise ValueError(f"Invalid AGE capture: {stem}")
    return files


def replay(work, expected_exe):
    exe = work/"age-asset.exe"
    if digest(exe) != expected_exe:
        raise ValueError("Unexpected renderer")
    frames = 0
    for stem, baseline, views in scenarios():
        out = work/"verification"/stem
        ssaa = read(work/baseline/"report.json")["ssaa"]
        result = run([exe, "check", stem+".age3d.at", out, "--baseline", baseline,
                      "--ssaa", str(ssaa)], cwd=work, capture_output=True)
        if result.returncode:
            raise RuntimeError(f"AGE replay failed: {stem} {result.stderr[-500:]!r}")
        report = read(out/"report.json")
        if not report["passed"] or sorted(v["name"] for v in report["shots"]) != sorted(views):
            raise ValueError(f"Incomplete AGE replay: {stem}")
        for shot in report["shots"]:
            if shot["inspection"]["baseline_mae"] != 0:
                raise ValueError(f"Pixel difference: {stem}/{shot['name']}")
        frames += len(views)
        print(stem, "verified", len(views), flush=True)
    if frames != sum(FRAMES.values()):
        raise ValueError("Incomplete V5 replay")
    print("Replayed", frames, "frames, maximum MAE 0")


def package(root, exe, archive, check=False):
    root = root.resolve()
    files = entries(root, exe)
    guide = GUIDE.encode("utf8")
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
    cli.add_argument("--replay", action="store_true", help="Verify all 84 frames with the packaged AGE")
    args = cli.parse_args()
    package(args.root, args.exe, args.archive, args.replay)

"""Make a new, offline AGE fitting review ZIP from the listed deliverables only."""
import argparse
from hashlib import sha256
import json
from pathlib import Path
from zipfile import ZIP_DEFLATED, ZipFile

from review import ADULTS, AGES, VIEWS

ACTORS = ADULTS + AGES
REFS = ("adult-face", "adult-body", "middle", "children", "seniors")
EXE = Path(__file__).resolve().parents[2] / "target/release/age-asset.exe"

README = """# AGE 数字人多视角拟合复评

先完整解压，保留 multiview 和 revision2 两个目录的相对位置。
在浏览器打开 multiview/index.html。离线看图无需启动程序。

## 如何审阅

1. 选择角色，依次看 AI 参考、AGE 拟合前和 AGE 拟合后。正侧面参考用于测量，斜脸和背面用于复测。
2. 点击图片放大，使用左右键切换镜头。重点检查纯侧面、张口与复位。年龄组穿运动服，服装外轮廓不能用来推断受遮挡部位的实际围度。
3. 查看误差汇总。分别比较头面和体型，留出视角用于拟合后的复测。误差降低只表示对应测量接近参考，仍需人工判断。
4. 原始读数见 multiview/fit-report.json。八份 controls/*.at 保存拟合参数，属于离线生产数据。额外匹配角度见 multiview/matched/angles.json，同目录 before、after 下按角色查看 matched.png。

## Windows x64 实机查看

在解压根目录打开 PowerShell，任选一行运行。需要可用的图形驱动。

    .\\age-asset.exe view multiview/adults.age3d.at
    .\\age-asset.exe view multiview/ages.age3d.at
    .\\age-asset.exe view multiview/f1.age3d.at

Tab 切换镜头，左键拖动旋转，滚轮缩放，空格暂停，Esc 退出。
可把 f1 替换为 m1、f2、m2、c1、c2、s1 或 s2。
两个合影场景的截图位于 multiview/adults/lineup.png 和 multiview/ages/lineup.png。
revision2 只附对照截图和署名。查看器载入的是 multiview 下的新版场景。

这些是合成实验角色，供本机评审。模型与改动署名见两目录的 CREDITS.md。
包内不含训练模型库、人脸检测器或拟合环境，无法从本包重新运行离线拟合。
"""


def load(path):
    return json.loads(path.read_text(encoding="utf-8-sig"))


def digest(path):
    return sha256(path.read_bytes()).hexdigest()


def entries(root, exe):
    """Map fixed ZIP entry names to files and their pre-pack hashes."""
    old = root.parent / "revision2"
    frozen, fit, meta = (load(root / name) for name in
                         ("frozen.json", "fit-report.json", "metadata.json"))
    images = load(root / "integrity.json")["frames"]
    angles = load(root / "matched/angles.json")
    previous = load(old / "verification.json")["reports"]
    refs = frozen["layout"]["sources"]
    if set(refs) != {f"refs/{name}.png" for name in REFS} or fit["refs"] != refs:
        raise ValueError("Reference set differs from the five frozen plates")
    if set(fit["people"]) != set(ACTORS) or meta["tool_sha256"] != frozen["renderer_sha256"]:
        raise ValueError("Incomplete fit or mismatched renderer")
    files = {}

    def add(path, name, expected=None):
        if not path.is_file() or path.is_symlink() or path.stat().st_size == 0:
            raise ValueError(f"Expected a nonempty regular file: {path}")
        checksum = digest(path)
        if name in files or (expected is not None and checksum != expected):
            raise ValueError(f"Duplicate path or stale input: {name}")
        files[name] = (path, checksum)

    def current(name, expected=None):
        add(root / name, "multiview/" + name, expected)

    add(exe, "age-asset.exe", frozen["renderer_sha256"])
    add(old / "CREDITS.md", "revision2/CREDITS.md")
    for name in ("index.html", "CREDITS.md", "fit-report.json", "metadata.json",
                 "frozen.json", "stage.age3d.at", "matched/angles.json"):
        current(name)
    for plate in REFS:
        name = f"refs/{plate}.png"
        current(name, refs[name])
    for key in ACTORS:
        current(f"controls/{key}.at", frozen["presets"][key])
        current(key + ".glb", meta["people"][key]["sha256"])
        for side in ("before", "after"):
            current(f"matched/{side}/{key}/matched.png", angles[key]["measurements"][side]["sha256"])
        for shot in VIEWS:
            name = f"{key}/{shot}.png"
            add(old / name, "revision2/" + name, previous[key]["png_sha256"][shot])
    for key in (*ACTORS, "adults", "ages"):
        view = images[key]
        names = set(VIEWS) if key in ACTORS else {"lineup"}
        report = load(root / key / "report.json")
        if (report["passed"] is not True or set(view["png_sha256"]) != names
                or {s["file"] for s in report["shots"]} != {s+".png" for s in names}):
            raise ValueError(f"Unexpected AGE shots for {key}")
        current(key + ".age3d.at", view["recipe_sha256"])
        current(key + "/report.json")
        for shot in sorted(names):
            current(f"{key}/{shot}.png", view["png_sha256"][shot])
    return files


def package(root, exe, archive):
    files = entries(root, exe)
    readme = README.encode("utf-8")
    with ZipFile(archive, "x", compression=ZIP_DEFLATED, compresslevel=5) as out:
        out.writestr("README.md", readme)
        for name, (path, _) in files.items():
            out.write(path, name)
    with ZipFile(archive) as check:
        if check.namelist() != ["README.md", *files] or check.read("README.md") != readme:
            raise ValueError("Unexpected ZIP paths or guide")
        for name, (_, expected) in files.items():
            if sha256(check.read(name)).hexdigest() != expected:
                raise ValueError(f"ZIP content mismatch: {name}")
    print(archive, len(files) + 1, "verified files,", archive.stat().st_size, "bytes,", digest(archive))


if __name__ == "__main__":
    parser = argparse.ArgumentParser(description=__doc__)
    parser.add_argument("root", type=Path, help="Path to multiview beside revision2")
    parser.add_argument("archive", type=Path, help="New ZIP file, must not exist")
    parser.add_argument("--exe", type=Path, default=EXE, help="AGE renderer used for this fit")
    args = parser.parse_args()
    package(args.root.resolve(), args.exe.resolve(), args.archive)

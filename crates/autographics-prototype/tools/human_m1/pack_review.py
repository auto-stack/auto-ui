"""Make a portable review with only declared outputs, never model source files."""
import argparse
from hashlib import sha256
from pathlib import Path
from zipfile import ZipFile, ZIP_DEFLATED

from review import ADULTS, AGES, ORIGINAL, REFERENCE_LABELS, VIEWS
from verify_revision import GROUPS, digest, load, verify

README = """# AGE 数字人灰模复评

解压整个目录，在浏览器打开 revision2/index.html。
“AI 与实机对照”将四组生成参考图和 AGE 实机图并列显示。
“版本对照”比较成年人的旧版与修订版。两版灯光、服装和局部取景有所调整。
组图为不同年龄组的合成样本，不对应真人。新一轮观感仍待人工确认。

Windows x64 用户也可在解压后的根目录打开 PowerShell，运行以下命令。

    .\\age-asset.exe view revision2/adults.age3d.at
    .\\age-asset.exe view revision2/ages.age3d.at
    .\\age-asset.exe view revision2/f1.age3d.at

单人编号依次为 f1、m1、f2、m2、c1、c2、s1、s2。
Tab 切换镜头，左键旋转，滚轮缩放，空格暂停，Esc 退出。
头颈和面部动作用于检查变形。全身仅做姿态展示。
署名见两版各自的 CREDITS.md。仅供本机评审。
"""


def package(root,exe,archive):
    revision=root/"revision2"
    report=load(revision/"verification.json")
    if digest(exe)!=report["tool_sha256"] or verify(revision)!=report:
        raise ValueError("Renderer or checked inputs changed")
    current=["CREDITS.md","index.html","metadata.json","verification.json","revision.at","stage.age3d.at"]
    current += ["refs/"+name+".png" for name in REFERENCE_LABELS]
    for name in (*ADULTS,*AGES,*GROUPS):
        current += [name+".age3d.at",name+".json",name+"/report.json",name+"/report.html"]
        if name not in GROUPS:
            current += [name+".glb",name+"-metrics.json"]
        current += [name+"/"+s+".png" for s in (("lineup",) if name in GROUPS else VIEWS)]
    previous=["CREDITS.md"]+[k+"/"+s+".png" for k in ADULTS for s in ORIGINAL]
    files=["revision2/"+p for p in current]+["final/"+p for p in previous]
    for rel in files:
        if not (root/rel).is_file():
            raise FileNotFoundError(rel)
    with ZipFile(archive,"x",compression=ZIP_DEFLATED,compresslevel=5) as z:
        z.writestr("README.md",README.encode("utf8"))
        z.write(exe,"age-asset.exe")
        for rel in files:
            z.write(root/rel,rel)
    with ZipFile(archive) as z:
        if z.testzip() or any(sha256(z.read(r)).hexdigest()!=digest(root/r) for r in files):
            raise ValueError("Archive mismatch")
    print(archive,archive.stat().st_size,digest(archive))


if __name__=="__main__":
    cli=argparse.ArgumentParser(description=__doc__)
    cli.add_argument("root",type=Path)
    cli.add_argument("archive",type=Path)
    cli.add_argument("--exe",type=Path,default=Path(__file__).resolve().parents[2]/"target/release/age-asset.exe")
    args=cli.parse_args()
    package(args.root,args.exe,args.archive)

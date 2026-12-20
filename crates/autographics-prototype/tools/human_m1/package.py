"""Pack only the M1 review artifacts. Never include research inputs or installed packages."""
import argparse
from hashlib import sha256
import json
from pathlib import Path
from zipfile import ZipFile, ZIP_DEFLATED

from gallery import IDS, VIEWS
from verify import verify

README = """# AGE 数字人 M1 · 本地验收

双击 index.html 可逐人或按视角比较四个成年样本。建议先看全身、纯侧脸和头部 45°，
再对比转头、张口、组合和复位。图像来自 AGE，详情见各目录的 report.json。
点击图片可放大。每人 16 帧，加一帧四人同台。

需要 Windows x64 和兼容显卡。在解压目录打开 PowerShell 执行

    .\\age-asset.exe view team.age3d.at
    .\\age-asset.exe view f1.age3d.at

将 f1 换为 m1、f2 或 m2 查看其他角色。左键环绕，滚轮缩放，空格暂停，
Tab 切换镜头，R 还原，Esc 退出。要复核一组基线，用一个新目录保存回放结果。

    .\\age-asset.exe check f1.age3d.at replay-f1 --baseline f1 --ssaa 2

四组测试按成年人群汇总尺寸拟合，未对应具体人物。年龄只标识输入组。
身体和身份来自 Anny。FLAME 2023 Open 提供动作。口腔和服装为检验轮廓的简化结构。
两个关节和三项形变只用于头颈检查。原生 FLAME 身份基及人物观感尚未验收。
模型来源、许可和更改见 CREDITS.md。包内不含原始模型库、研究输入和训练数据。
"""


def package(root, exe, destination):
    check = verify(root)
    if json.loads((root/"verification.json").read_text(encoding="utf8")) != check:
        raise ValueError("Review data changed")
    meta = json.loads((root/"geometry.json").read_text(encoding="utf8"))
    if sha256(exe.read_bytes()).hexdigest() != meta["tool_sha256"]:
        raise ValueError("Renderer differs from the one used for the capture")
    files = ["CREDITS.md","geometry.json","verification.json","index.html","stage.age3d.at"]
    for name in (*IDS,"team"):
        files += [name+".age3d.at", name+"/report.json", name+"/report.html"]
        if name!="team":
            files.append(name+".glb")
        files += [name+"/"+key+".png" for key in (VIEWS if name!="team" else ["lineup"])]
    with ZipFile(destination,"x",compression=ZIP_DEFLATED,compresslevel=6) as z:
        z.write(exe, "age-asset.exe")
        z.writestr("README.md", README.encode("utf8"))
        for rel in files:
            z.write(root/rel, rel)
    with ZipFile(destination) as z:
        if z.testzip() or set(z.namelist()) != set(files+["age-asset.exe","README.md"]):
            raise ValueError("ZIP verification failed")
    print(destination,destination.stat().st_size,"bytes",sha256(destination.read_bytes()).hexdigest())


if __name__=="__main__":
    cli=argparse.ArgumentParser(description=__doc__)
    cli.add_argument("root", type=Path)
    cli.add_argument("destination", type=Path)
    cli.add_argument("--exe", type=Path, default=Path(__file__).resolve().parents[2]/"target/release/age-asset.exe")
    arg=cli.parse_args()
    package(arg.root,arg.exe,arg.destination)

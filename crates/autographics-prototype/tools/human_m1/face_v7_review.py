"""V7 offline triads, matched expressions, and a three-light comparison."""
from argparse import ArgumentParser
import json
from pathlib import Path

from face_v6_review import (
    DOWNLOADS, FRAMES, MOTION, PEOPLE, PHASES, cases, scenarios, still_layout,
    evidence_paths as paired_evidence, motion_layout, template as paired_template, read
)
from pack_nose import digest
from verify import require

LIGHTS = {"left":"左侧光", "right":"右侧光", "grazing":"掠射光"}
LIGHT_MANIFEST = "lights/lighting.json"
LIGHT_FILES = tuple(f"lights/{light}/{phase}_{key}.png"
                    for light in LIGHTS for key in PEOPLE for phase in PHASES)


def evidence_paths():
    yield from paired_evidence()
    yield LIGHT_MANIFEST
    yield from LIGHT_FILES


def template():
    # Only adapt the static template. Preserve the numeric evidence unchanged.
    header, script = paired_template()
    header = header.replace("FACE　06", "FACE　07").replace(
        '<a href="validation.html">独立验证</a>',
        '<a href="lights.html">三向光照</a><a href="validation.html">分区验证</a>')
    script = script.replace("V6","V7").replace("V5","V6")
    script = script.replace("比较鼻翼、上唇和面颊在同一动作下的轮廓与衔接。",
                            "比较眼睑、面颊、鼻翼和唇缝在同一动作下的变化。")
    return header, script


def pages(root):
    from face_v7_validation_ui import validation_page, lights_page
    report = read(root/"report.json")
    require(report["version"]==7 and report["frames_by_section"]==FRAMES
            and report["frame_count"]==sum(FRAMES.values()) and report["lighting_frame_count"]==len(LIGHT_FILES)
            and report["total_frames"]==sum(FRAMES.values())+len(LIGHT_FILES),"Incomplete V7 evidence")
    for name in (*DOWNLOADS,LIGHT_MANIFEST,*LIGHT_FILES):
        require(digest(root/name)==report["files_sha256"][name],f"Changed {name}")
    require(read(root/LIGHT_MANIFEST)["files"]=={n:report["files_sha256"][n] for n in LIGHT_FILES},
            "Different or unexpected lighting frames")
    yield "validation.html", validation_page(root)
    yield "lights.html", lights_page()
    header, script = template()
    columns = {k:report[k] for k in ("people","studies","files_sha256")}
    for kind in FRAMES:
        if kind=="motion":
            layout = motion_layout(root, report)
            layout.update(heading="眼周与口唇动作对照",labels=["","AGE V6","AGE V7"])
        else:
            layout = still_layout(root, dict(version=4, **columns), kind)
            layout.update(labels=["AI 参考","AGE V6","AGE V7"],
                          heading="成人面部对照" if kind=="people" else "三组鼻型与上唇对照")
        names = {"index":None, **{k:k for k in PEOPLE}} if kind=="people" else {kind:None}
        data = json.dumps(layout,ensure_ascii=True,allow_nan=False).replace("<","\\u003c")
        for name,sheet in names.items():
            body = script.replace("__SHEET__", json.dumps(sheet))
            yield name+".html", header+body.replace("__DATA__",data)


def build(root):
    for name,page in dict(pages(root)).items():
        (root/name).write_text(page,encoding="utf8")
        print(root/name)


if __name__=="__main__":
    cli=ArgumentParser(description=__doc__)
    cli.add_argument("root",type=Path)
    build(cli.parse_args().root.resolve())

"""Offline whole-face, calibrated capture and V7/V8 comparison pages."""
from argparse import ArgumentParser
from pathlib import Path
import json

from face_v7_review import (FRAMES,PHASES,PEOPLE,LIGHTS,LIGHT_FILES,LIGHT_MANIFEST,cases,scenarios,
    evidence_paths as original_files,read,template as earlier,motion_layout,still_layout)
from face_v8_whole import ANGLES
from face_v8_gallery import whole_page
from mv_measure import digest
from verify import require


def evidence_paths():
    yield from original_files()
    yield from ("whole.json","contacts.json","calibration.json","refs/adult-face.png")
    for key,_,_,folders in cases():
        for phase,folder in zip(PHASES,folders):
            yield f"{folder}/{key}_whole.age3d.at"
            yield f"whole/{phase}/{key}/report.json"
            for angle in ANGLES:
                yield f"whole/{phase}/{key}/{angle}.png"


def upgrade(body):
    return body.replace("V7","V8").replace("V6","V7").replace("FACE　07","FACE　08")


def links(body):
    return body.replace('<a href="index.html"', '<a href="whole.html">整脸</a><a href="calibration.html">实扫</a><a href="index.html"',1)


def pages(root):
    from face_v8_validation_ui import calibration_page,validation_page
    from face_v7_validation_ui import lights_page
    report=read(root/"report.json")
    require(report["version"]==8 and report["whole_frame_count"]==60 and report["total_frames"]==172,
            "Expected all V8 paired frames")
    for name in evidence_paths():
        require(digest(root/name)==report["files_sha256"][name],"Evidence changed "+name)
    yield "whole.html",whole_page(root)
    yield "validation.html",validation_page(root)
    yield "calibration.html",calibration_page(root)
    yield "lights.html",links(upgrade(lights_page()))
    header,script=earlier()
    header=links(upgrade(header))
    script=upgrade(script)
    columns={k:report[k] for k in ("people","studies","files_sha256")}
    for kind in FRAMES:
        if kind=="motion":
            layout=motion_layout(root,report)
            layout.update(heading="眼周与口腔动作",labels=["","AGE V7","AGE V8"])
        else:
            layout=still_layout(root,dict(version=4,**columns),kind)
            layout.update(labels=["AI 参考","AGE V7","AGE V8"],
                          heading="成人鼻唇特写" if kind=="people" else "三组典型鼻型")
        names={"index":None,**{k:k for k in PEOPLE}} if kind=="people" else {kind:None}
        data=json.dumps(layout,ensure_ascii=True,allow_nan=False).replace("<","\\u003c")
        for name,sheet in names.items():
            body=script.replace("__SHEET__",json.dumps(sheet))
            yield name+".html",header+body.replace("__DATA__",data)


if __name__=="__main__":
    cli=ArgumentParser(description=__doc__)
    cli.add_argument("root",type=Path)
    args=cli.parse_args()
    for name,page in dict(pages(args.root)).items():
        (args.root/name).write_text(page,encoding="utf8")
        print(name)

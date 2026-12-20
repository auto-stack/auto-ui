"""Build six local AGE V4 review pages with original image crops."""
from nose_v4_evidence import evidence_page
from argparse import ArgumentParser
from hashlib import sha256
import json
from pathlib import Path

from nose_v3_review import (EXTRA, PEOPLE, PHASES, STUDIES, VARIANTS, VIEWS,
                            HEADER as V3_HEADER, SCRIPT as V3_SCRIPT,
                            bounds, number, read, shot_data, size)


LIGHTS = {"left": "左侧光", "right": "右侧光", "top": "顶光", "back": "逆光"}
PANELS = {
    "people": ("成人鼻部对照", ["AI 参考", "AGE 鼻部 V3", "AGE 鼻部 V4"]),
    "studies": ("精细鼻型对照", ["AI 参考", "精细 V3", "精细 V4"]),
    "lights": ("四向光照对照", ["", "AGE 鼻部 V3", "AGE 鼻部 V4"]),
}
DOWNLOADS = {"calibration.json": "标定数据", "shape.json": "形状数据"}


def manifest(root, report, kind):
    if report["version"] != 4:
        raise ValueError("Expected V4 measurements")
    study = kind == "studies"
    lights = kind == "lights"
    views = LIGHTS if lights else VIEWS
    extra = EXTRA if kind == "people" else {}
    variants = VARIANTS if study else PHASES
    folder = "" if kind == "people" else kind+"/"
    people, actors = {}, {}
    inputs = sha256()

    def image(name):
        path = root/name
        fingerprint = sha256(path.read_bytes())
        saved = report.get("files_sha256", {}).get(name)
        if saved is not None and saved != fingerprint.hexdigest():
            raise ValueError(f"Changed image: {name}")
        inputs.update(name.encode("utf8"))
        inputs.update(fingerprint.digest())
        return size(path)

    for key in (STUDIES if study else PEOPLE):
        item = report[kind][key]
        people[key] = item.get("label", "鼻型样本") if study else PEOPLE[key]
        actor = dict(shots={}, summary=[])
        actors[key] = actor
        if not lights:
            plate = ("studies" if study else "refs")+"/"+key+".png"
            actor.update(plate=plate, size=image(plate))
            actor["summary"] = [
                dict(label=m["label"], unit=m.get("unit") or "", value=number(m.get("value")))
                for m in item.get("summary", [])
            ]
        for lens in views | extra:
            files = [f"{folder}{phase}/{key}/{lens}.png" for phase in variants]
            if image(files[0]) != image(files[1]):
                raise ValueError(f"Unpaired dimensions: {files}")
            if lights:
                view = item[lens]
            else:
                view = {} if lens in extra else item["views"][lens]
            box = bounds(view, lens, actor["size"]) if not lights and lens in views else None
            actor["shots"][lens] = shot_data(view, files, box)

    title, columns = PANELS[kind]
    return dict(kind=kind, heading=title, labels=columns, people=people, actors=actors,
                views=views, extras=extra, image_sha256=inputs.hexdigest())


# Only the frozen template text is adapted. Inject V4 readings afterwards to
# preserve every report label, ordinal, number and note.
def template():
    header = V3_HEADER.replace("NOSE　03", "NOSE　04").replace("三向光照", "四向光照")
    downloads = "".join(f'<a href="{file}" download>{label} ↓</a>' for file, label in DOWNLOADS.items())
    header = header.replace('<a href="report.json"', '<a href="evidence.html">分项与实拍拟合</a>'+downloads+'<a href="report.json"')
    header = header.replace("</style>", """
.light-grid{grid-template-columns:repeat(4,minmax(0,1fr))}
.light-grid .plate{height:min(29vh,23vw)}
.light-grid .note{line-height:1.45}
.top .tools{gap:12px}
@media(max-width:1150px){
 .light-grid{grid-template-columns:repeat(2,minmax(0,1fr))}
 .light-grid .plate{height:min(31vh,40vw)}
}
@media(max-width:760px){
 .light-grid{grid-template-columns:1fr}
 .light-grid .cards .plate{height:47vw}
 .top .tools{gap:8px}
 nav button{overflow-wrap:anywhere;min-width:0}
}
</style>""")
    script = V3_SCRIPT.replace("V3", "V4").replace("V2", "V3").replace("三向", "四向")
    script = script.replace("精细模型 → 参数模型", "精细 V3 → 精细 V4")
    script = script.replace("精细 → 参数。三维偏差以重建模型为基准。", "精细 V3 → 精细 V4。")
    return header, script


def pages(root):
    yield "evidence.html", evidence_page(root)
    header, script = template()
    report = read(root/"report.json")
    for kind in PANELS:
        data = json.dumps(manifest(root, report, kind), ensure_ascii=True, allow_nan=False)
        names = {"index": None, **{k:k for k in PEOPLE}} if kind == "people" else {kind:None}
        for name, sheet in names.items():
            body = script.replace("__SHEET__", json.dumps(sheet))
            yield name+".html", header + body.replace("__DATA__", data.replace("<", "\\u003c"))


def build(root):
    for filename in DOWNLOADS:
        read(root/filename)
    for name, text in dict(pages(root)).items():
        (root/name).write_text(text, encoding="utf8")
        print(root/name)


if __name__ == "__main__":
    parser = ArgumentParser(description=__doc__)
    parser.add_argument("root", type=Path)
    build(parser.parse_args().root.resolve())

"""Offline AI, AGE V5 and AGE V6 comparisons, including paired facial motion."""
from argparse import ArgumentParser
import json
from pathlib import Path

from nose_v3_review import HEADER, SCRIPT, PEOPLE, PHASES, VIEWS, read, shot_data, size
from nose_v4_review import manifest as still_layout
from nose_v5_review import cases, scenarios as still_scenes
from pack_nose import digest


MOTION = {"rest":"中性", "smile":"表情", "open":"张口", "turn":"转头张口"}
FRAMES = {"people":48, "studies":36, "motion":16}
DOWNLOADS = {"shape.json":"形状数据", "midface.json":"面部轮廓", "validation.json":"验证摘要"}


def scenarios():
    yield from still_scenes()
    for phase in PHASES:
        for key in PEOPLE:
            stem = f"motion/{phase}/{key}"
            yield stem, stem, MOTION


def evidence_paths():
    """Whitelist only finished products. Keep diagnostics and inputs local."""
    yield from DOWNLOADS
    for _, params, plate, _ in cases():
        yield params
        yield plate
    stages = set()
    for stem, _, views in scenarios():
        stage = stem.rsplit("/", 1)[0]+"/stage.age3d.at"
        if stage not in stages:
            stages.add(stage)
            yield stage
        yield stem+".age3d.at"
        yield stem+".glb"
        yield stem+"/report.json"
        for name in views:
            yield f"{stem}/{name}.png"


def motion_layout(root, report):
    actors = {}
    for key in PEOPLE:
        shots = {}
        for name in MOTION:
            files = [f"motion/{phase}/{key}/{name}.png" for phase in PHASES]
            for path in files:
                if digest(root/path) != report["files_sha256"][path]:
                    raise ValueError(f"Changed motion frame: {path}")
            if size(root/files[0]) != size(root/files[1]):
                raise ValueError(f"Unpaired motion frame size: {files}")
            time = report["validation"]["motion"][key]["before"]["times"][name]
            shots[name] = shot_data(dict(note=f"动作时刻 {time:g} 秒"), files, None)
        actors[key] = dict(shots=shots, summary=[])
    return dict(kind="motion", actors=actors, people=PEOPLE, views=MOTION, extras={},
                heading="鼻唇与面颊动作对照", labels=["", "AGE V5", "AGE V6"])


def template():
    links = '<a href="motion.html">面部动作</a><a href="validation.html">独立验证</a>'
    links += "".join(f'<a href="{name}" download>{label} ↓</a>' for name,label in DOWNLOADS.items())
    header = HEADER.replace("NOSE　03", "FACE　06").replace('<a href="lights.html">三向光照</a>', links)
    header = header.replace("</style>", """
.light-grid{grid-template-columns:repeat(4,minmax(0,1fr))}
.light-grid .plate{height:min(29vh,23vw)}
@media(max-width:1100px){
 .light-grid{grid-template-columns:repeat(2,minmax(0,1fr))}
 .light-grid .plate{height:min(32vh,40vw)}
}
@media(max-width:760px){
 .light-grid{grid-template-columns:1fr}
 .light-grid .cards .plate{height:47vw}
 .top .tools{gap:8px}
}
</style>""")
    # Reuse the existing paired-shot gallery for four expressions without
    # inventing moving reference frames. Replace only the frozen template text.
    script = SCRIPT.replace("V3","V6").replace("V2","V5")
    script = script.replace("精细模型 → 参数模型", "精细 V5 → 精细 V6")
    script = script.replace("精细 → 参数。三维偏差以重建模型为基准。", "精细 V5 → 精细 V6。")
    script = script.replace("kind==='lights'", "kind==='motion'")
    script = script.replace("三向光照用于观察同一角色在不同光向下的响应。请分别比较各方向的亮度与阴影。",
                            "每对画面使用同一场景、镜头和动作时刻。动作镜头没有对应的 AI 参考，仅供目视对照。")
    script = script.replace("比较鼻翼下缘、鼻孔内壁及高光随灯位的变化。",
                            "比较鼻翼、上唇和面颊在同一动作下的轮廓与衔接。")
    return header, script.replace("三向总览", "动作总览").replace("三向光照", "四个动作")


def pages(root):
    from face_v6_validation_ui import validation_page
    report = read(root/"report.json")
    if report["version"] != 6 or report["frames_by_section"] != FRAMES:
        raise ValueError("Expected a complete 100-frame V6 comparison")
    for name in DOWNLOADS:
        if digest(root/name) != report["files_sha256"][name]:
            raise ValueError(f"Changed {name}")
    header, script = template()
    yield "validation.html", validation_page(root)
    columns = {k:report[k] for k in ("people","studies","files_sha256")}
    for kind in FRAMES:
        if kind == "motion":
            layout = motion_layout(root, report)
        else:
            # V4 and later share the original six-view plate and metric layout.
            layout = still_layout(root, dict(version=4, **columns), kind)
            layout["labels"] = ["AI 参考", "AGE V5", "AGE V6"]
            layout["heading"] = "成人鼻唇与面颊对照" if kind=="people" else "三组鼻型与上唇对照"
        names = {"index":None, **{k:k for k in PEOPLE}} if kind=="people" else {kind:None}
        data = json.dumps(layout, ensure_ascii=True, allow_nan=False).replace("<", "\\u003c")
        for name, sheet in names.items():
            body = script.replace("__SHEET__", json.dumps(sheet))
            yield name+".html", header + body.replace("__DATA__", data)


def build(root):
    for name, page in dict(pages(root)).items():
        (root/name).write_text(page, encoding="utf8")
        print(root/name)


if __name__=="__main__":
    cli = ArgumentParser(description=__doc__)
    cli.add_argument("root", type=Path)
    build(cli.parse_args().root.resolve())

"""Offline AI reference / AGE V4 / AGE V5 review. No model or screenshot edits."""
from argparse import ArgumentParser
import json
from pathlib import Path

from nose_v3_review import EXTRA, HEADER, PEOPLE, PHASES, SCRIPT, STUDIES, VARIANTS, VIEWS, read
from nose_v4_review import manifest as v4_layout
from pack_nose import digest
from nose_v5_sections import sections
from nose_v5_validation import validation_page


DOWNLOADS = {"shape.json": "形状数据", "holdout.json": "留出验证"}
FRAMES = {"people":48, "studies":36}


def cases():
    """Only these five cases and their ten complete AGE scenes are published."""
    for key in PEOPLE:
        yield key, f"controls/{key}.at", f"refs/{key}.png", PHASES
    for key in STUDIES:
        yield key, f"studies/{key}.at", f"studies/{key}.png", tuple("studies/"+v for v in VARIANTS)


def scenarios():
    for key, _, _, folders in cases():
        for folder in folders:
            stem = f"{folder}/{key}"
            yield stem, stem, VIEWS | EXTRA if key in PEOPLE else VIEWS


def evidence_paths():
    """Common allowlist for the report and ZIP. Excludes training data and trial caches."""
    yield "transfer.json"
    yield "holdout-protocol.json"
    yield from DOWNLOADS
    for key, params, plate, _ in cases():
        yield params
        yield plate
    for folder in (*PHASES, *("studies/"+v for v in VARIANTS)):
        yield folder+"/stage.age3d.at"
    for stem, _, views in scenarios():
        yield stem+".age3d.at"
        yield stem+".glb"
        yield stem+"/report.json"
        for name in views:
            yield f"{stem}/{name}.png"


def pages(root):
    report = read(root/"report.json")
    if report["version"] != 5 or report["frames_by_section"] != FRAMES:
        raise ValueError("Expected a complete 84-frame V5 comparison")
    for name in DOWNLOADS:
        if digest(root/name) != report["files_sha256"][name]:
            raise ValueError(f"Changed {name}")
    # Keep the existing two-column measurement schema and image slot renderer.
    # The adapter is local to presentation. All report values are inserted last.
    columns = {k:report[k] for k in ("people","studies","files_sha256")}
    downloads = "".join(f'<a href="{name}" download>{title} ↓</a>' for name,title in DOWNLOADS.items())
    nav='<a href="sections.html">网格剖面</a><a href="validation.html">独立验证</a>'
    header = HEADER.replace("NOSE　03", "NOSE　05").replace('<a href="lights.html">三向光照</a>', nav+downloads)
    yield "sections.html",sections(root)
    yield "validation.html",validation_page(root)
    script = SCRIPT.replace("V3","V5").replace("V2","V4")
    script = script.replace("精细模型 → 参数模型","精细 V4 → 精细 V5")
    script = script.replace("精细 → 参数。三维偏差以重建模型为基准。","精细 V4 → 精细 V5。")
    for kind in FRAMES:
        layout = v4_layout(root, dict(version=4, **columns), kind)
        if kind == "studies":
            layout.update(heading="精细鼻型对照", labels=["AI 参考", "精细 V4", "精细 V5"])
            names = {"studies":None}
        else:
            layout.update(heading="成人鼻部对照", labels=["AI 参考", "AGE 鼻部 V4", "AGE 鼻部 V5"])
            names = {"index":None, **{k:k for k in PEOPLE}}
        data = json.dumps(layout, ensure_ascii=True, allow_nan=False).replace("<", "\\u003c")
        for name, sheet in names.items():
            body = script.replace("__SHEET__", json.dumps(sheet))
            yield name+".html", header+body.replace("__DATA__", data)


def build(root):
    for name, page in dict(pages(root)).items():
        (root/name).write_text(page, encoding="utf8")
        print(root/name)


if __name__ == "__main__":
    parser = ArgumentParser(description=__doc__)
    parser.add_argument("root", type=Path)
    build(parser.parse_args().root.resolve())

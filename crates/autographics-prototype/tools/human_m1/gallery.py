"""Build the offline AGE M1 review page beside the original AGE screenshots."""
import argparse
import json
from hashlib import sha256
import struct
from pathlib import Path

IDS = ("f1", "m1", "f2", "m2")
VIEWS = {
    "front": "全身正面", "quarter": "全身 45°", "side": "全身侧面", "back": "全身背面",
    "face": "正脸", "oblique": "头部 45°", "profile": "纯侧脸", "rear": "后脑",
    "high": "俯视", "low": "仰视", "turn": "转头", "talk": "张口",
    "both": "转头并张口", "expression": "表情", "gaze": "视线", "reset": "复位",
}


def require_png(path):
    with path.open("rb") as stream:
        header = stream.read(24)
    if (header[:16] != b"\x89PNG\r\n\x1a\n\x00\x00\x00\rIHDR"
            or not all(struct.unpack(">II", header[16:]))):
        raise ValueError(f"Missing PNG signature, IHDR or dimensions in {path}")


def metadata(root):
    here = Path(__file__).resolve()
    candidates = [here.with_name("cn-adults.at"), root / "cn-adults.at"]
    if len(here.parents) > 4:
        candidates.append(here.parents[4] / "docs/research/human_m1/cn-adults.at")
    source = next((p for p in candidates if p.is_file()), None)
    if source is None:
        raise FileNotFoundError("Place cn-adults.at beside gallery.py or in the review directory")
    cases = json.loads(source.read_text(encoding="utf-8"))["cases"]
    held = {}
    measures = root.parent/"head/head-report.json"
    geometry = root/"geometry.json"
    if measures.is_file() and geometry.is_file():
        fitted = json.loads(measures.read_text(encoding="utf-8"))
        scene = json.loads(geometry.read_text(encoding="utf-8"))
        if not (sha256(source.read_bytes()).hexdigest() == fitted["data_sha256"]
                == scene["measurements_sha256"]):
            raise ValueError("Inconsistent gallery measurements")
        held = fitted["cases"]
    people = []
    for actor in IDS:
        for view in VIEWS:
            require_png(root / actor / f"{view}.png")
        report = json.loads((root / actor / "report.json").read_text(encoding="utf-8-sig"))
        if not isinstance(report["passed"], bool):
            raise ValueError(f"Invalid passed flag for {actor}")
        case = cases[actor]
        sex = {"male": "男", "female": "女"}[case["sex"]]
        age = case["age_years"]
        body = case["body"]
        note = ""
        if actor in held:
            row = held[actor]["withheld_residual_mm"]
            note = (f"留出偏差　面宽 {row['face_width_mm']:+.2f}　"
                    f"鼻尖至枕后 {row['profile_depth_mm']:+.2f} mm")
        people.append({
            "residual": note,
            "id": actor,
            "label": f"{sex} · {age} 岁",
            "height": f"{body['height_mm'] / 10:g}",
            "mass": f"{body['mass_kg']:g}",
            "waist": f"{body['waist_mm'] / 10:g}",
            "hip": f"{body['hip_mm'] / 10:g}",
            "device": f"{report['adapter']} · {report['backend']}",
            "passed": report["passed"],
        })
    require_png(root / "team/lineup.png")
    return {"people": people, "views": list(VIEWS.items())}


PAGE = """<!doctype html>
<html lang="zh-CN">
<head>
<meta charset="utf-8">
<meta name="viewport" content="width=device-width, initial-scale=1">
<title>AGE Human · M1 灰模审阅</title>
<style>
*{box-sizing:border-box}
:root{--ink:#182922;--soft:#54645e;--rule:#d3dad4;--paper:#f5f6f2;--accent:#b34b2c}
body{margin:0;background:var(--paper);color:var(--ink);font:15px/1.6 system-ui,"Microsoft YaHei",sans-serif;font-variant-numeric:tabular-nums}
main{max-width:1800px;margin:auto;padding:22px clamp(12px,3vw,58px) 38px}
h1,h2,p{margin:0}h1{font:600 clamp(26px,2vw,36px)/1.35 "Songti SC",SimSun,serif;letter-spacing:.06em}
button,a{font:inherit;color:inherit;cursor:pointer}button{border:0;background:transparent;padding:7px 12px;border-radius:5px}
button:hover{background:#e4e8e2}button:focus-visible,a:focus-visible{outline:3px solid #d17a34;outline-offset:2px}
button[aria-pressed=true]{background:var(--ink);color:#fff}a{text-underline-offset:4px}
small,p,footer{color:var(--soft);font-size:13px}
.flex,nav{display:flex;flex-wrap:wrap;align-items:center;gap:7px}.spread{justify-content:space-between;gap:12px}
.eyebrow{border-top:2px solid var(--ink);padding-top:10px;letter-spacing:.16em;color:var(--soft);font:600 12px/1.7 system-ui}
.eyebrow span:first-child{color:var(--accent)}
header{margin:16px 0}header p{margin-top:5px}
nav{padding:3px;border:1px solid var(--rule);border-radius:7px;gap:2px}
#switcher{border-top:1px solid var(--rule);padding:12px 0;gap:4px}
#switcher button{padding:6px 10px;font-size:14px}
#switcher .divider{width:1px;background:var(--rule);height:16px;margin:auto 5px}
#grid{display:grid;grid-template-columns:repeat(4,minmax(0,1fr));gap:clamp(10px,1vw,20px)}
article{min-width:0;border:1px solid var(--rule);border-radius:7px;overflow:hidden;background:white}
.photo{display:block;padding:0;background:#e1e5e2;width:100%;border-radius:0;cursor:zoom-in}
.photo:focus-visible{outline-offset:-3px}
.photo img{display:block;width:100%;height:auto;max-height:64vh;object-fit:contain}
.details{padding:10px clamp(8px,1vw,18px) 13px}
h2{font-size:16px;font-weight:600}b{font:500 19px/1.6 Georgia,serif;color:var(--accent);margin-right:8px}
.details p{padding-top:7px;border-top:1px solid #eaede8;margin-top:6px}
.details a{font-size:12px;color:#416558}a.warn{color:#9c3e14;font-weight:700}
#grid.single .photo img{max-height:43vh}
#grid.team{grid-template-columns:minmax(0,1fr)}#grid.team .photo img{max-height:78vh}
footer{border-top:1px solid var(--rule);margin-top:18px;padding-top:12px}
#device{font-size:12px;margin-top:5px;overflow-wrap:anywhere}
#credit{margin-top:4px}#credit a{margin-left:6px;white-space:nowrap}
dialog{background:#15201c;color:#fff;padding:0;border:0;border-radius:8px;width:min(96vw,1800px);max-width:96vw;max-height:96dvh}
dialog::backdrop{background:#0a1110df}dialog button:hover{background:#35453e}
dialog .flex{padding:8px 14px}dialog a{font-size:14px}dialog button{font-size:16px}
#stage{overflow:auto;max-height:calc(94dvh - 74px);display:grid;background:#101814}
#stage img{width:100%;height:calc(94dvh - 74px);object-fit:contain;margin:auto;cursor:zoom-in}
#stage.zoom img{width:auto;height:auto;cursor:zoom-out}
@media(max-width:1000px){#grid{grid-template-columns:repeat(2,minmax(0,1fr))}.details p{font-size:12px}}
@media(max-width:620px){main{padding-top:12px}.eyebrow{letter-spacing:.06em;font-size:11px}
header p{font-size:12px}#switcher button{padding:5px 7px;font-size:13px}#switcher .divider{display:none}
h2{font-size:14px}.details p{line-height:1.6}dialog .flex{padding:6px;gap:6px}dialog button{padding:5px 8px;font-size:14px}
#stage img{height:calc(94dvh - 116px)}}
</style>
</head>
<body>
<main>
<div class="flex spread eyebrow"><span>AGE / HUMAN　 M1</span><span>合成样本　·　待人工审核</span></div>
<header class="flex spread">
<div><h1>数字人灰模审阅</h1><p>四个合成成年样本，Anny 体型与身份，FLAME Open 动作转移。对照头身比例、侧脸与头颈衔接。</p></div>
<nav aria-label="浏览模式"><button>四人对照</button><button>按人查看</button><button>合影</button></nav>
</header>
<div class="flex" id="switcher" role="group" aria-label="选择视图或样本"></div>
<section id="grid" aria-live="polite"></section>
<footer>
<div class="flex spread"><span>点击图片放大，左右键切换角度，Esc 关闭。</span><span id="passed"></span></div>
<p>年龄取统计组中点。身高、体重、腰围、臀围为分组均值目标，非实测结果。留出偏差为模型测量减对应组的参考值。程序检查不能代替视觉评审。</p>
<p id="credit">本组角色用 Anny 拟合体型和脸型，用 FLAME 2023 Open 驱动面部动作。FLAME 原生身份形变基尚待验证。<a href="./CREDITS.md" target="_blank" rel="noopener">模型来源与署名</a></p>
<p id="device"></p>
</footer>
</main>
<dialog aria-label="原图查看"><div class="flex spread">
<strong id="caption"></strong><div>
<button id="prev" aria-label="上个角度">←</button><button id="next" aria-label="下个角度">→</button>
<a id="source" target="_blank" rel="noopener">原图</a>
<button id="close">关闭 ×</button></div></div>
<div id="stage"><img alt=""></div></dialog>
<script>
'use strict';
const {people,views}=__METADATA__;
const $=q=>document.querySelector(q), nav=[...document.querySelectorAll('nav button')];
const grid=$('#grid'), bar=$('#switcher'), modal=$('dialog'), stage=$('#stage');
let mode=0, person=0, view=0;
const mod=(n,k)=>(n+k)%k;
const name=p=>p.id.toUpperCase()+' · '+p.label;
function el(tag, parent, text, css) {
  const e=document.createElement(tag);
  if (text!==undefined) e.textContent=text;
  if (css) e.className=css;
  parent.append(e);
  return e;
}
function info(i,j) {
  if(mode===2) return ['team/lineup.png','合影'];
  return [people[i].id+'/'+views[j][0]+'.png',name(people[i])+'　'+views[j][1]];
}
function card(i,j) {
  const [src,title]=info(i,j), a=el('article',grid);
  const thumb=el('button',a,'','photo'), img=el('img',thumb);
  img.alt=title;img.src=src;
  thumb.onclick=()=>{ person=i; view=j; show(); };
  if(mode===2) return;
  const p=people[i], d=el('div',a,'','details'), row=el('div',d,'','flex spread');
  const label=el('h2',row);
  el('b',label,mode===0?p.id.toUpperCase():String(j+1).padStart(2,'0'));
  label.append(mode===0?p.label:views[j][1]);
  if(mode===0 || j===0) {
    const report=el('a',row,p.passed?'程序检查通过':'程序检查异常',p.passed?'':'warn');
    report.href=p.id+'/report.json';report.target='_blank';report.rel='noopener';
    el('p',d,'目标　'+p.height+' cm　'+p.mass+' kg　腰 '+p.waist+' / 臀 '+p.hip+' cm');
    if(p.residual) el('p',d,p.residual);
  }
}
function render() {
  nav.forEach((b,i)=>b.setAttribute('aria-pressed',String(i===mode)));
  grid.className=['','single','team'][mode];
  grid.replaceChildren();bar.replaceChildren();
  const labels=mode===0?views.map(v=>v[1]):mode===1?people.map(name):[];
  labels.forEach((label,i)=>{
    if(mode===0 && [4,8,10].includes(i)) el('span',bar,'','divider');
    const b=el('button',bar,label);
    b.setAttribute('aria-pressed',String(i===(mode===0?view:person)));
    b.onclick=()=>{ if(mode===0) view=i; else person=i; render(); };
  });
  if(mode===0) people.forEach((_,i)=>card(i,view));
  else if(mode===1) views.forEach((_,j)=>card(person,j));
  else card(person,view);
}
function show() {
  const [src,title]=info(person,view);
  $('#caption').textContent=title;
  $('#source').href=src;
  $('#prev').hidden=$('#next').hidden=mode===2;
  stage.classList.remove('zoom');stage.scrollTop=stage.scrollLeft=0;
  const image=$('#stage img');image.alt=title;image.src=src;
  if(!modal.open) modal.showModal();
}
function step(direction) {
  if(mode===2) return;
  view=mod(view+direction,views.length);
  if(modal.open || mode===1) show(); else render();
}
nav.forEach((b,i)=>b.onclick=()=>{mode=i;render();});
$('#prev').onclick=()=>step(-1);$('#next').onclick=()=>step(1);
$('#close').onclick=()=>modal.close();
modal.onclick=e=>{if(e.target===modal) modal.close();};
modal.onclose=()=>{if(mode===0) render();};
stage.onclick=()=>stage.classList.toggle('zoom');
document.onkeydown=e=>{
  if(e.altKey||e.ctrlKey||e.metaKey) return;
  if(['ArrowLeft','ArrowRight'].includes(e.key)) {e.preventDefault();step(e.key==='ArrowRight'?1:-1);}
};
$('#passed').textContent='程序检查通过 '+people.filter(p=>p.passed).length+' / '+people.length;
$('#device').textContent=[...new Set(people.map(p=>p.device))].join('　/　');
render();
</script>
</body>
</html>
"""


def main():
    parser = argparse.ArgumentParser(description=__doc__)
    parser.add_argument("root", type=Path, help="Directory with f1, m1, f2, m2 and team")
    root = parser.parse_args().root
    data = json.dumps(metadata(root), ensure_ascii=True, allow_nan=False).replace("<", "\\u003c")
    target = root / "index.html"
    target.write_text(PAGE.replace("__METADATA__", data), encoding="utf-8")
    print(target)


if __name__ == "__main__":
    main()

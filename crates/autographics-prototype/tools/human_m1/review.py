"""Build the offline AGE Human M1 revision review. Usage: review.py REVISION_DIR."""
import argparse
import json
import math
from pathlib import Path
from urllib.parse import quote

ADULTS = ("f1", "m1", "f2", "m2")
AGES = ("c1", "c2", "s1", "s2")
ORIGINAL = {
    "front": "全身正面", "quarter": "全身 45°", "side": "全身侧面", "back": "全身背面",
    "face": "正脸", "oblique": "头部 45°", "profile": "纯侧脸", "rear": "后脑",
    "high": "俯视", "low": "仰视", "turn": "转头", "talk": "张口",
    "both": "转头并张口", "expression": "表情", "gaze": "视线", "reset": "复位",
}
VIEWS = {**ORIGINAL, "openprofile": "张口侧面", "open45": "张口 45°"}
REFERENCE_LABELS = {
    "adult-body": "成人体态", "adult-face": "成人面部", "adult-jaw": "下颌与张口", "ages": "年龄差异",
}


def check_png(path):
    with path.open("rb") as stream:
        header = stream.read(24)
    if (header[:16] != b"\x89PNG\r\n\x1a\n\x00\x00\x00\rIHDR"
            or len(header) != 24 or not int.from_bytes(header[16:20], "big")
            or not int.from_bytes(header[20:], "big")):
        raise ValueError(f"Invalid PNG header: {path}")


def manifest(root):
    raw = json.loads((root / "metadata.json").read_text(encoding="utf-8-sig"))["people"]
    people = []
    for key in ADULTS + AGES:
        entry = raw[key]
        label, height = entry["label"], entry["height_mm"]
        if (not isinstance(label, str) or not label.strip()
                or type(height) not in (int, float) or not math.isfinite(height) or height <= 0):
            raise ValueError(f"Invalid label or height_mm for {key}")
        for shot in VIEWS:
            check_png(root / key / (shot + ".png"))
        old = []
        if key in ADULTS:
            for shot in ORIGINAL:
                image = root.parent / "final" / key / (shot + ".png")
                if image.is_file():
                    check_png(image)
                    old.append(shot)
        people.append({"id": key, "label": label, "height": f"{height / 10:g}", "old": old})
    refs = []
    order = list(REFERENCE_LABELS)

    def rank(path):
        return (order.index(path.stem) if path.stem in order else len(order), path.name)

    for path in sorted((root / "refs").glob("*.png"), key=rank):
        check_png(path)
        refs.append({"id":path.stem, "title": REFERENCE_LABELS.get(path.stem, path.stem),
                     "src": "refs/" + quote(path.name)})
    return {"people": people, "views": list(VIEWS.items()), "refs": refs,
            "credits": (root / "CREDITS.md").is_file()}


PAGE = r"""<!doctype html>
<html lang="zh-CN"><head>
<meta charset="utf-8">
<meta name="viewport" content="width=device-width, initial-scale=1">
<title>AGE Human · 数字人对照审阅</title>
<style>
*{box-sizing:border-box}
:root{--paper:#f6f5f1;--ink:#192f2a;--quiet:#57645f;--line:#d4d8cf;--amber:#99431e}
body{margin:0;background:var(--paper);color:var(--ink);font:14px/1.6 system-ui,"Microsoft YaHei",sans-serif;font-variant-numeric:tabular-nums}
main{max-width:1920px;margin:auto;padding:20px clamp(16px,3.3vw,64px) 40px}
p,h1,h2,figure{margin:0}
button,a{color:inherit;font:inherit;cursor:pointer}
button{padding:6px 12px;background:transparent;border:0;border-radius:5px}
button:hover{background:#e2e7e1}
button[aria-pressed=true]{background:var(--ink);color:white}
button:focus-visible,a:focus-visible{outline:3px solid #d87439;outline-offset:2px}
a{text-underline-offset:4px}
.flex,#filters>div,figcaption{display:flex;align-items:center;gap:8px;flex-wrap:wrap}
.between,figcaption{justify-content:space-between}
.mark{border-top:2px solid var(--ink);padding-top:10px;letter-spacing:.18em;font-size:11px;font-weight:650}
.mark b{color:var(--amber)}.mark span{letter-spacing:.1em;font-weight:500;color:var(--quiet)}
h1{font:600 clamp(27px,2.2vw,39px)/1.4 "Songti SC",SimSun,serif;letter-spacing:.055em}
header{margin:14px 0}nav{border:1px solid var(--line);border-radius:8px;padding:3px}
nav.flex{gap:2px}nav button{padding:6px 15px}
#ai{color:var(--amber)}#ai[aria-pressed=true]{background:var(--amber);color:white}
#bar{border-top:1px solid var(--line);padding:10px 0 8px}
#context{color:var(--quiet);font-size:13px}
#filters{margin-bottom:12px}
#filters>div{gap:3px;padding:2px 0}
#filters span{font-size:12px;color:var(--quiet);margin-right:6px;letter-spacing:.12em}
#filters button{padding:5px 9px;font-size:13px}
#filters button[aria-pressed=true]{background:#d8e6de;color:#163b2e;font-weight:650}
#filters i{width:1px;background:var(--line);height:16px;margin:0 3px}
#grid{display:grid;grid-template-columns:repeat(4,minmax(0,1fr));gap:clamp(12px,1vw,24px)}
#grid.compare{grid-template-columns:repeat(2,minmax(0,1fr))}
#grid.reference{grid-template-columns:1.05fr 1fr;align-items:start;gap:22px}
.refs-list{display:grid;gap:6px;grid-template-columns:repeat(var(--cols),minmax(0,1fr))}
.refs-list .photo{background:#3c4048}
.refs-list .photo img{max-height:26vh}
.refs-list figcaption{padding:3px 0;display:block;white-space:nowrap;text-align:center;font-size:12px}
.refs-list figcaption h2{font-size:12px;font-weight:500}
.refs-list h2 b{font:600 12px system-ui;margin-right:5px}
.refs-list figcaption span{display:none}
.reference h3{font-size:13px;letter-spacing:.05em;margin:0 0 7px}
.ref-title{color:var(--amber)}
@media(max-width:980px){#grid.reference{grid-template-columns:1fr}}
figure{min-width:0}
.photo{display:block;width:100%;padding:0;border-radius:6px;overflow:hidden;background:#e4e7e3;cursor:zoom-in}
.photo img{display:block;width:100%;height:auto;max-height:61vh;object-fit:contain}
.single .photo img{max-height:44vh}
.compare .photo img{max-height:65vh}
.reference .photo img{max-height:72vh}
figcaption{padding:10px 1px 9px;gap:4px;color:var(--quiet);border-bottom:1px solid var(--line);font-size:12px}
h2{color:var(--ink);font-weight:620;font-size:15px}
h2 b{font:500 19px/1.25 Georgia,serif;color:var(--amber);margin-right:10px}
#reference-note{padding:8px 12px;color:#843c1c;background:#f6e7d6;border-left:3px solid #ba6b3d;margin-bottom:12px}
#reference-note a{margin-left:1em}
footer{margin-top:20px;font-size:13px;color:var(--quiet)}
dialog{color:#fff;background:#172421;border:0;border-radius:9px;padding:0;width:min(96vw,2000px);max-width:96vw;max-height:96dvh}
dialog::backdrop{background:#0a1311e3}dialog button:hover{background:#354941}
dialog>div.flex{padding:9px 14px}dialog a{padding:4px 7px}
#stage{display:grid;background:#101715;overflow:auto;max-height:calc(94dvh - 76px)}
#stage img{display:block;object-fit:contain;margin:auto;cursor:zoom-in;width:100%;height:calc(94dvh - 76px)}
#stage.zoom img{width:auto;height:auto;min-width:125%;cursor:zoom-out}
@media(max-width:980px){#grid{grid-template-columns:repeat(2,minmax(0,1fr))}.mark{letter-spacing:.1em}nav button{padding:5px 11px}}
@media(max-width:620px){main{padding:12px}.mark{font-size:10px}.mark span{letter-spacing:0}
header{margin:8px 0 12px}nav.flex{width:100%;gap:1px}nav button{flex:1;padding:5px 0;font-size:13px}
#filters i{display:none}#filters button{padding:5px 6px}#filters span{margin-right:0}
#grid{gap:10px}h2{font-size:13px}h2 b{font-size:16px;margin-right:6px}
figcaption{align-items:start;flex-direction:column;font-size:11px}
#stage,#stage img{max-height:calc(94dvh - 136px)}dialog>div.flex{padding:6px 8px}
dialog button{padding:4px 7px}#context,footer{font-size:12px}}
</style>
</head>
<body>
<main>
<div class="flex between mark"><b>AGE　/　HUMAN　 M1</b><span>修订 02　 ·　 待人工审阅</span></div>
<header class="flex between">
<h1>数字人对照审阅</h1>
<nav class="flex" aria-label="浏览方式">
<button id="group">四人对照</button><button id="compare">版本对照</button>
<button id="single">按人查看</button><button id="ai">AI 与实机对照</button>
</nav>
</header>
<div class="flex between" id="bar"><div id="cohorts" class="flex"></div><p id="context"></p></div>
<div id="filters"></div>
<p id="reference-note" hidden></p>
<section id="grid" aria-live="polite"></section>
<footer class="flex between">
<p>点击图片放大，再次点击查看细节。左右键换镜头，Esc 关闭。</p>
<a href="CREDITS.md" id="credit" target="_blank" rel="noopener">模型来源与署名</a>
<p><a href="adults/lineup.png">成年组合影</a>　<a href="ages/lineup.png">儿童与老人合影</a></p>
<p id="footnote">年龄与身高为样本配置，身高以厘米标注。各图按画幅显示，请勿直接按屏幕像素比较人物身高。</p>
</footer>
</main>
<dialog aria-label="放大查看"><div class="flex between">
<strong id="caption"></strong>
<div class="flex"><button id="previous" aria-label="上一张">←</button><button id="next" aria-label="下一张">→</button>
<button id="swap">切换版本</button><a id="original" target="_blank" rel="noopener">查看原图</a>
<button id="close">关闭 ×</button></div></div><div id="stage"><img alt=""></div></dialog>
<script>
'use strict';
const {people,views,refs,credits}=__DATA__;
const $=q=>document.querySelector(q), dialog=$('dialog'), grid=$('#grid'), filters=$('#filters');
const all=views.map((_,j)=>j), cohorts=['成年组 · 泳装','年龄组 · 运动衣与长裤'];
let mode='group',person=0,shot=0,ref=0,old=false;
const selected=refs.findIndex(item=>item.id===location.hash.slice(1));
if(selected>=0){mode='ai';ref=selected}
const group=()=>Math.floor(person/4);
const name=i=>people[i].id.toUpperCase()+'　'+people[i].label;
const before=i=>all.filter(j=>people[i].old.includes(views[j][0]));
const shots=()=>mode==='compare'?before(person):all;
const entry=(parent,tag,text,cls)=>{
  const el=document.createElement(tag);
  if(text!==undefined) el.textContent=text;
  if(cls) el.className=cls;
  parent.append(el);
  return el;
};
function btn(parent,label,pressed,action) {
  const b=entry(parent,'button',label);
  b.setAttribute('aria-pressed',String(pressed));
  b.onclick=()=>{action();render()};
}
function row(title){
  const r=entry(filters,'div');entry(r,'span',title);return r;
}
function info(i,j,previous=false){
  if(mode==='ai' && j===-1) return {url:refs[ref].src,code:'AI',label:refs[ref].title,detail:'美术参考图'};
  const p=people[i], [file,angle]=views[j], tag=previous?'原版':'新版';
  const url=(previous?'../final/':'')+p.id+'/'+file+'.png';
  if(mode==='ai') return {url,code:p.id.toUpperCase(),label:angle,detail:'AGE 实机'};
  if(mode==='group')return {url,code:p.id.toUpperCase(),label:p.label,detail:p.height+' cm　·　'+angle};
  if(mode==='compare') return {url,code:previous?'01':'02',label:tag+'实机',detail:name(i)+'　·　'+angle};
  return {url,code:String(j+1).padStart(2,'0'),label:angle,detail:name(i)};
}
function card(i,j,previous=false,parent=grid){
  const {url,code,label,detail}=info(i,j,previous);
  const fig=entry(parent,'figure'), button=entry(fig,'button','','photo');
  const image=entry(button,'img'); image.alt=code+' '+label+' '+detail;image.src=url;
  const cap=entry(fig,'figcaption'), h=entry(cap,'h2');entry(h,'b',code);h.append(label);entry(cap,'span',detail);
  button.onclick=()=>{person=i;shot=j;old=previous;show()};
}
const plates={
  'adult-body':[[0,1],[0,1,2,3],'参考图的腿更长，站距较小。注意实机肩颈、腰线和手臂与躯干的间距。'],
  'adult-face':[[0,1],[4,5,6],'对照眉弓、鼻翼与下颌角。实机的眼睑、眉毛和唇缘仍较简化。'],
  'adult-jaw':[[0],[6,16,5,17],'参考图含三个开口程度。实机以侧面和 45° 分别对照闭口与张口，留意下巴后退和牙齿露出的范围。'],
  'ages':[[4,5,6,7],[0,5],'按女童、男童、老年女性、老年男性排列。对照头身比例和面部年龄感。发型和衣褶为简化几何。']
};
function matrix(){
  const [ids,angles]=plates[refs[ref].id]||[[0],[4]];
  return ids[0]===4?angles.flatMap(j=>ids.map(i=>[i,j])):ids.flatMap(i=>angles.map(j=>[i,j]));
}
function render(){
  if(mode==='compare'){
    if(!before(person).length) person=people.findIndex(p=>p.old.length);
    if(!shots().includes(shot))shot=shots()[0];
  }
  for(const b of document.querySelectorAll('nav button'))b.setAttribute('aria-pressed',String(b.id===mode));
  filters.replaceChildren();grid.replaceChildren();$('#cohorts').replaceChildren();
  $('#reference-note').hidden=mode!=='ai';
  $('#footnote').hidden=mode==='ai';$('#credit').hidden=!credits||mode==='ai';
  grid.className=mode;
  if(mode==='ai'){
    grid.className='reference';
    entry($('#cohorts'),'strong','AI 美术参考');
    $('#context').textContent='参考图　'+(ref+1)+' / '+refs.length;
    const r=row('主题');
    refs.forEach((item,k)=>btn(r,item.title,k===ref,()=>ref=k));
    const key=refs[ref].id, left=entry(grid,'section'),right=entry(grid,'section');
    $('#reference-note').textContent=plates[key]?.[2] || 'AI 美术参考图仅用于视觉讨论。';
    entry(left,'h3','AI 生成的造型参考','ref-title'); card(person,-1,false,left);
    entry(right,'h3','AGE 实机渲染 · 点击任意镜头放大');
    const cells=entry(right,'div',undefined,'refs-list');
    cells.style.setProperty('--cols',key==='adult-face'?3:key==='adult-jaw'?2:4);
    matrix().forEach(([i,j])=>card(i,j,false,cells));
    return;
  }
  if(mode==='compare'){
    entry($('#cohorts'),'strong','成年组　原版与新版实机');
    $('#context').textContent='同一样本、同名镜头。两版相机和服装可能有差异，仅对照共有镜头。';
  }else{
    cohorts.forEach((label,k)=>btn($('#cohorts'),label,k===group(),()=>person=k*4+person%4));
    $('#context').textContent=mode==='single'?'AGE 新版实机　·　'+name(person)+'　'+people[person].height+' cm　·　18 个镜头':
      'AGE 新版实机　·　'+views[shot][1]+'　·　'+(shot+1)+' / '+views.length;
  }
  if(mode!=='group'){
    const r=row('人物');
    people.forEach((p,i)=>{
      if((mode==='compare'&&p.old.length)||(mode==='single'&&Math.floor(i/4)===group()))
        btn(r,name(i),person===i,()=>person=i);
    });
  }
  if(mode!=='single'){
    const r=row('镜头');
    for(const j of shots()){
      if([4,8,10,16].includes(j))entry(r,'i');
      btn(r,views[j][1],shot===j,()=>shot=j);
    }
  }
  if(mode==='group')for(let i=group()*4;i<group()*4+4;i++)card(i,shot);
  if(mode==='single')all.forEach(j=>card(person,j));
  if(mode==='compare'){card(person,shot,true);card(person,shot);}
}
function show(){
  const {url,code,label,detail}=info(person,shot,old);
  $('#caption').textContent=code+'　'+label+'　'+detail;
  $('#original').href=url;$('#swap').hidden=mode!=='compare';
  $('#swap').textContent=old?'看新版':'看原版';
  const stage=$('#stage'), img=$('#stage img');
  stage.classList.remove('zoom');stage.scrollTop=stage.scrollLeft=0;
  img.alt=$('#caption').textContent;img.src=url;
  if(!dialog.open)dialog.showModal();
}
function step(n){
  if(mode==='ai'&&dialog.open&&shot!==-1){
    const pairs=matrix(), index=pairs.findIndex(([i,j])=>i===person&&j===shot);
    [person,shot]=pairs[(index+n+pairs.length)%pairs.length];
  }else if(mode==='ai')ref=(ref+n+refs.length)%refs.length;
  else{const ids=shots();shot=ids[(ids.indexOf(shot)+n+ids.length)%ids.length];}
  if(dialog.open||mode==='single')show();else render();
}
$('#ai').hidden=!refs.length;
$('#compare').hidden=!people.some(p=>p.old.length);
for(const b of document.querySelectorAll('nav button'))b.onclick=()=>{mode=b.id;old=false;render()};
$('#previous').onclick=()=>step(-1);$('#next').onclick=()=>step(1);
$('#close').onclick=()=>dialog.close();$('#swap').onclick=()=>{old=!old;show()};
$('#stage img').onclick=()=>$('#stage').classList.toggle('zoom');
dialog.onclick=e=>{if(e.target===dialog)dialog.close()};
dialog.onclose=()=>{if(shot===-1)shot=0;if(mode!=='single')render()};
window.addEventListener('hashchange',()=>{
  const k=refs.findIndex(item=>item.id===location.hash.slice(1));
  if(k>=0){ref=k;mode='ai';old=false;render()}
});
document.onkeydown=e=>{
  if(e.altKey||e.metaKey||e.ctrlKey)return;
  if(e.key==='ArrowRight'||e.key==='ArrowLeft'){e.preventDefault();step(e.key==='ArrowRight'?1:-1)}
};
render();
</script></body></html>
"""


def main():
    parser = argparse.ArgumentParser(description=__doc__)
    parser.add_argument("root", type=Path)
    root = parser.parse_args().root.resolve()
    data = json.dumps(manifest(root), ensure_ascii=True, allow_nan=False).replace("<", "\\u003c")
    out = root / "index.html"
    out.write_text(PAGE.replace("__DATA__", data), encoding="utf-8")
    print(out)


if __name__ == "__main__":
    main()

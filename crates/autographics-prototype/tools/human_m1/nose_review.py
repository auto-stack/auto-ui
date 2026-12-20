"""Build a local nose review and two full six-view sheets without rewriting images."""
import argparse
import json
import math
from pathlib import Path
from struct import unpack

PEOPLE = {"f1": "女 · 22 岁", "m1": "男 · 22 岁"}
VIEWS = {
    "front": "正视", "left": "朝左 45°", "profile": "左侧 90°",
    "right": "朝右 45°", "low": "仰视 30°", "base": "仰视 65°",
}
EXTRA = {
    "face": "整脸", "talk": "张口", "reset": "复位",
    "openprofile": "侧面张口", "oblique": "斜侧", "fullprofile": "完整侧脸",
}
PHASES = ("before", "after")
SUPPLEMENTS = {"transfer.json": "配准与迁移摘要", "NOTICES.md": "授权说明"}


def size(path):
    with path.open("rb") as stream:
        block = stream.read(24)
    if len(block) == 24:
        sig, w, h = unpack(">16sII", block)
        if sig == b"\x89PNG\r\n\x1a\n\x00\x00\x00\rIHDR" and w and h:
            return w, h
    raise ValueError(f"Invalid PNG header: {path}")


def method(item, fallback=""):
    explicit = item.get("method") or item.get("mode")
    if explicit:
        return {"manual": "人工标注", "visual": "目视复核", "auto": "自动测量", "automatic": "自动测量",
                "mixed": "人工与自动"}.get(explicit, explicit)
    note = str(item.get("note") or "")
    if "人工" in note and "自动" in note:
        return "人工与自动"
    if "人工" in note:
        return "人工标注"
    if "自动" in note:
        return "自动测量"
    return fallback or "方法未注明"


def manifest(root):
    report = json.loads((root / "report.json").read_text(encoding="utf-8-sig"))
    version = report.get("version", 1)
    if type(version) is not int or version not in (1, 2):
        raise ValueError(f"Unknown nose report version: {version}")
    actors = {}
    for key in PEOPLE:
        person = report["people"][key]
        plate = f"refs/{key}.png"
        w, h = size(root / plate)
        shots = {}
        for name in VIEWS | EXTRA:
            files = [f"{phase}/{key}/{name}.png" for phase in PHASES]
            if name in EXTRA and not all((root / f).is_file() for f in files):
                continue
            for path in files:
                size(root / path)
            if name in EXTRA:
                shots[name] = dict(files=files)
                continue
            view = person["views"][name]
            box = view["box"]
            x, y, right, bottom = box
            if not (all(type(i) is int for i in box) and
                    0 <= x < right <= w and 0 <= y < bottom <= h):
                raise ValueError(f"Bad {key}/{name} reference bounds: {box}")
            rows = []
            for m in view.get("metrics", []):
                values = [m.get(k) for k in ("reference", "before", "after")]
                if not all(v is None or (type(v) in (float, int) and math.isfinite(v))
                           for v in values):
                    raise ValueError(f"Bad {key}/{name} metric: {m['label']}")
                rows.append(dict(label=m["label"], unit=m.get("unit") or "",
                                 how=method(m, method(view)), values=values))
            extra = view.get("extra_mae") if version == 2 else None
            if extra is not None and (not isinstance(extra, dict) or not extra.get("label")
                                      or not {"unit", "before", "after"} <= extra.keys()):
                raise ValueError(f"Invalid {key}/{name} extra_mae")
            for pair in (view.get("ratio_mae"), extra):
                if pair is None:
                    continue
                for k in PHASES:
                    n = pair[k]
                    if n is not None and (type(n) not in (int, float) or not math.isfinite(n) or n < 0):
                        raise ValueError(f"Invalid {key}/{name} MAE")
            shots[name] = dict(box=box, rows=rows, note=view.get("note") or "", files=files,
                               errors=view.get("ratio_mae"), stability=view.get("min_stability"),
                               extra=extra)
        actors[key] = dict(plate=plate, size=[w, h], shots=shots)
    supplements = {p: label for p, label in SUPPLEMENTS.items() if (root / p).is_file()}
    return dict(actors=actors, people=PEOPLE, views=VIEWS, extras=EXTRA,
                version=version, supplements=supplements)


HTML = r"""<!doctype html>
<html lang="zh-CN">
<head>
<meta charset="utf-8">
<meta name="viewport" content="width=device-width, initial-scale=1">
<title>AGE Human · 鼻部多视角审阅</title>
<style>
:root{--ink:#182f31;--soft:#506668;--line:#d2dcda;--paper:#f6f7f4;--rust:#984210;--jade:#046859}
*{box-sizing:border-box}
body{margin:0;color:var(--ink);background:var(--paper);font:14px/1.6 system-ui,"Microsoft YaHei",sans-serif;font-variant-numeric:tabular-nums}
p,h1,h2,figure{margin:0}h1{font-weight:620;letter-spacing:.04em;font-size:clamp(23px,1.9vw,34px)}
h2{font-size:16px;font-weight:650}p,small{color:var(--soft);font-size:13px}small{display:block}
a,button,select{color:inherit;font:inherit;cursor:pointer}a{text-underline-offset:4px}
button,select{border:0;border-radius:5px;background:transparent;padding:6px 12px}
button:hover{background:#e2e9e5}
button:focus-visible,a:focus-visible{outline:3px solid #d98554;outline-offset:2px}
button[aria-pressed=true],.strong{background:var(--ink);color:#fff}
.strong:hover{background:#375754}
main{max-width:1900px;margin:auto;padding:0 clamp(12px,2.8vw,50px) 30px}
.row,.tools,nav,figcaption,footer{display:flex;align-items:center;gap:7px;flex-wrap:wrap}
.row,figcaption,footer{justify-content:space-between}
.top{border-top:4px solid var(--ink);padding-top:9px;margin-bottom:8px}
.brand{letter-spacing:.2em;font-size:11px;color:var(--jade);font-weight:670}
.top a,footer{font-size:13px;color:var(--soft)}.top .tools{gap:16px}
nav,select{border:1px solid var(--line);background:white}nav{padding:3px;gap:2px;border-radius:8px}
#controls{margin:12px 0 15px;border-block:1px solid var(--line);padding:8px 0}
#angles button[aria-pressed=true]{background:#d5eae2;color:#064c41;font-weight:630}
.bar{margin:12px 0 8px}.bar .tag{font:520 19px Georgia,serif;color:var(--rust);margin-right:9px}
.cards{display:grid;grid-template-columns:repeat(3,minmax(0,1fr));gap:14px}
.cards.pair{grid-template-columns:repeat(2,minmax(0,1fr))}
.cards.solo{grid-template-columns:minmax(0,1fr)}
main .cards.solo .plate{height:clamp(350px,63vh,880px)}
#columns:not(:empty){display:flex;flex-wrap:wrap;gap:4px;align-items:center}
#columns button{font-size:13px;padding:4px 10px}
#columns small{margin-left:6px}
.numbers{display:grid;grid-template-columns:repeat(auto-fit,minmax(min(265px,100%),1fr));gap:9px;margin:12px 0 0}
.numbers>div{background:white;padding:9px 15px;border-left:3px solid #8fa49c}
.numbers .curve{border-color:#5074a1}
.numbers strong{display:inline-block;font-size:17px;font-weight:600;margin-right:10px;font-variant-numeric:tabular-nums}
.numbers .kind{margin-right:7px;letter-spacing:.08em;font-size:10px;font-weight:700;color:#3d5e88}
.numbers .flag{font-size:12px;font-weight:540}
figure{overflow:hidden;background:white;border-radius:8px;border:1px solid var(--line);min-width:0}
figcaption{padding:8px 13px;font-weight:600}
figcaption a{font-weight:400;font-size:13px}
.ai figcaption,.ai.label{background:#fcf1df;color:var(--rust)}
.current figcaption,.current.label{background:#e1eee8;color:var(--jade)}
.current{border-color:#8db8ac}
.plate{display:grid;place-items:center;grid-template:minmax(0,1fr)/minmax(0,1fr);position:relative;
container-type:size;overflow:hidden;background:#e0e5e3;height:clamp(320px,50vh,760px)}
.plate>img,.slot{display:block;min-height:0;min-width:0;width:100%;height:100%;object-fit:contain}
.slot{position:relative;overflow:hidden;width:min(100cqw,calc(100cqh * var(--ratio)));height:auto;aspect-ratio:var(--ratio)}
.slot img{position:absolute;display:block;max-width:none}
.plate img{user-select:none;-webkit-user-drag:none}
.plate button{position:absolute;inset:0;cursor:zoom-in;background:transparent}
.plate button:focus-visible{outline-offset:-4px}
.dual .plate{height:clamp(250px,33vh,470px)}
.note{padding:8px 0}
.scroll{overflow-x:auto}
table{border-collapse:collapse;white-space:nowrap;width:100%;background:#fff;text-align:right}
th,td{padding:7px 13px;border-bottom:1px solid var(--line)}
th{font-size:13px;font-weight:550;background:#eaeFEB}
th:first-child,td:first-child{text-align:left}
.down{color:var(--jade)}.up{color:#ac361c}.same{color:#766333}
footer{border-top:1px solid var(--line);padding-top:16px;margin-top:20px}
.sheet main{max-width:none;padding:0 1.6vw 12px}.sheet .top{margin-bottom:6px}
.sheet #app{overflow-x:auto}
.matrix{display:grid;grid-template-columns:76px repeat(6,minmax(0,1fr));gap:5px;min-width:1050px;margin-top:6px}
.matrix .label{display:grid;place-content:center;text-align:center;font-weight:650;background:#e5ebe9;border-radius:4px}
.matrix .ai.label{background:#fceedd}.matrix .current.label{background:#d8eee6}
.matrix .plate{height:clamp(158px,15vw,350px);border-radius:5px}
.matrix .col{text-decoration:none;text-align:center;font-size:15px;padding:4px}
.matrix .col:hover{text-decoration:underline}
.matrix .measure{text-align:center;font-size:12px;color:var(--soft);padding-top:3px}
.sheet footer{margin-top:10px;padding-top:8px}
dialog{max-width:97vw;width:min(97vw,2600px);max-height:97dvh;padding:0;border:none;border-radius:9px;background:#172d2c;color:white}
dialog::backdrop{background:#101a1ae0}
dialog .row{padding:8px 12px}dialog .tools{gap:3px}dialog button{padding:5px 9px}
dialog button:hover,dialog button[aria-pressed=true]{background:#456760}
dialog figure{border-radius:0;border:none;background:#2b4340}
dialog .plate{height:calc(95dvh - 148px);background:#102122}
dialog .cards{gap:2px}
dialog .plate.move{cursor:grab;touch-action:none}dialog .plate.move:active{cursor:grabbing}
@media(max-width:850px){
 main .cards{gap:6px}main .plate,.dual .plate{height:35vw;min-height:200px}
 main .bar p{width:100%}
 figcaption{padding:6px 8px}
 .top .tools{gap:10px}#angles button{padding:6px 8px}
}
@media(max-width:630px){
 .top{font-size:12px}.brand{letter-spacing:.12em}nav{width:100%}nav button{flex:1;font-size:13px;padding:6px 0}
 main .cards:not(.solo){grid-template-columns:repeat(2,minmax(0,1fr))}
 main .ai{grid-column:1/-1}main .cards .ai .plate{height:33vh}
 main .cards .plate{height:54vw}figcaption,figcaption a{font-size:12px}
 th,td{padding:6px;font-size:12px}th:first-child,td:first-child{position:sticky;left:0;background:white}
 .sheet main{padding:0 12px 10px}.matrix .label{position:sticky;left:0;z-index:1}
 .matrix .plate{height:180px}
 dialog .row{padding:6px;gap:5px}dialog button,dialog a{font-size:13px;padding:4px 6px}
 dialog .plate{height:calc(92dvh - 190px)}dialog .cards:not(.solo) .plate{height:45vw}
 dialog figcaption{display:block}dialog figcaption a{display:block;padding:0}
 #hint{display:none}}
@media print{.matrix{min-width:0}.matrix .plate{height:14vw}.top .tools,footer a{display:none}}
</style>
</head><body>
<main>
<div class="row top"><span class="brand">AGE　/　HUMAN　　NOSE　01</span>
<div class="tools"><a href="index.html">逐镜对照</a><a href="f1.html">F1 六视图</a><a href="m1.html">M1 六视图</a><a href="report.json" target="_blank" rel="noopener">测量报告 ↗</a></div></div>
<header class="row"><h1 id="title">鼻部多视角审阅</h1><nav id="people" aria-label="切换人物"></nav></header>
<section id="controls" class="row">
<div id="angles" class="tools"></div>
<div class="tools"><button id="prev" aria-label="上一镜头">←</button>
<button id="next" aria-label="下一镜头">→</button>
<button id="expand" class="strong">放大对照　⤢</button></div>
</section>
<div id="columns"></div>
<div id="app"></div>
<footer><span id="info"></span><a href="CREDITS.md" target="_blank" rel="noopener">模型来源与署名 ↗</a></footer>
</main>
<dialog id="modal" aria-label="放大查看">
<div class="row"><strong id="caption"></strong><div class="tools" id="modes"></div>
<div class="tools"><button id="minus" aria-label="缩小">−</button><button id="zoom" title="复位">100%</button>
<button id="plus" aria-label="放大">＋</button><button id="close">关闭 ×</button></div></div>
<div id="large"></div>
<div class="row"><button id="left">← 上一镜头</button><span id="hint">滚轮缩放 · 拖动平移 · 点击百分比复位</span><button id="right">下一镜头 →</button></div>
</dialog>
<script>
'use strict';
const {actors,people,views,extras,version,supplements}=__DATA__;
const sheet=__SHEET__;
const $=s=>document.querySelector(s),app=$('#app'),modal=$('#modal');
const revised=version===2;
const labels=revised?['AI 参考','AGE 鼻部 V1','AGE 鼻部 V2']:['AI 参考','AGE 调整前','AGE 调整后'];
const kinds=['ai','past','current'];
const main=Object.keys(views),other=Object.keys(extras);
const name=k=>k.toUpperCase()+'　'+people[k],title=v=>views[v]||extras[v];
const choices=k=>k==='both'?Object.keys(actors):[k];
const available=k=>main.concat(other.filter(v=>choices(k).every(id=>actors[id].shots[v])));
let key='f1',view='front',zoomed,largeShot,index,scale=1,dx=0,dy=0;
let column=-1;
function el(node,tag,text='',cls=''){
 const element=document.createElement(tag);element.textContent=text;
 if(cls)element.className=cls;node.append(element);return element;
}
function link(node,text,url){
 const a=el(node,'a',text);a.href=url;a.target='_blank';a.rel='noopener';return a;
}
function button(node,text,on,fn){
 const b=el(node,'button',text);b.setAttribute('aria-pressed',String(on));b.onclick=fn;return b;
}
function plate(node,id,v,i,large=false){
 const a=actors[id],shot=a.shots[v],frame=el(node,'div','','plate');
 const alt=name(id)+' · '+title(v)+' · '+labels[i];
 if(i===0){
  const [x,y,r,b]=shot.box,[w,h]=a.size;
  const slot=el(frame,'div','','slot');slot.style.setProperty('--ratio',(r-x)/(b-y));
  const img=el(slot,'img');img.alt=alt;img.src=a.plate;
  Object.assign(img.style,{width:100*w/(r-x)+'%',height:100*h/(b-y)+'%',left:-100*x/(r-x)+'%',top:-100*y/(b-y)+'%'});
 }else{
  const img=el(frame,'img');img.alt=alt;img.src=shot.files[i-1];
 }
 if(!large){
  const b=el(frame,'button');b.setAttribute('aria-label','放大 '+alt);b.onclick=()=>show(id,v,i);
 }else{
  let start;
  frame.onpointerdown=e=>{
   if(scale<=1)return;
   frame.setPointerCapture(e.pointerId);start=[e.clientX,e.clientY,dx,dy]
  };
  frame.onpointermove=e=>{
   if(!start)return;
   dx=start[2]+(e.clientX-start[0])/frame.clientWidth;
   dy=start[3]+(e.clientY-start[1])/frame.clientHeight;
   move();
  };
  frame.onpointerup=frame.onpointercancel=()=>{start=null};
 }
}
function cards(node,id,v,selected=-1,large=false){
 const a=actors[id],shot=a.shots[v],indices=selected>=0?[selected]:shot.box&&selected===-1?[0,1,2]:[1,2];
 const grid=el(node,'section','',indices.length===1?'cards solo':indices.length===2?'cards pair':'cards');
 for(const i of indices){
   const fig=el(grid,'figure','',kinds[i]),cap=el(fig,'figcaption',labels[i]);
   link(cap,i===0?'参考原图 ↗':'原图 ↗',i===0?a.plate:shot.files[i-1]);
   plate(fig,id,v,i,large);
 }
}
const fmt=n=>n===null?'不可测':Number(n.toFixed(4)).toLocaleString('zh-CN',{maximumFractionDigits:4});
function trend(pair){
 if(!pair||pair.before===null||pair.after===null)return ['不可测',''];
 const d=pair.after-pair.before;
 if(Math.abs(d)<1e-10)return ['持平','same'];
 const amount=Math.abs(d)<.0001?'不足 0.0001':fmt(Math.abs(d));
 return [(d>0?'增大 ':'减少 ')+amount,d>0?'up':'down'];
}
function summary(shot){
 if(!shot.errors&&!shot.extra&&!Number.isFinite(shot.stability))return;
 const grid=el(app,'div','','numbers');
 function pairRow(pair,label,unit,curve){
  if(!pair)return;
  const block=el(grid,'div','',curve?'curve':'');
  const heading=el(block,'small');
  if(curve)el(heading,'span','CURVE','kind');
  heading.append(label+(unit?' · '+unit:''));
  el(block,'strong',fmt(pair.before)+' → '+fmt(pair.after));
  const [text,cls]=trend(pair);
  el(block,'span',text,'flag '+cls);
 }
 pairRow(shot.errors,'原三项比例平均绝对差','百分点',false);
 if(shot.extra)pairRow(shot.extra,shot.extra.label,shot.extra.unit,true);
 const quality=el(grid,'div');
 el(quality,'small','最低稳定度');
 const score=shot.stability;
 el(quality,'strong',Number.isFinite(score)?score.toFixed(3):'未提供');
 if(Number.isFinite(score)&&score<.30)el(quality,'span','偏低，仅供趋势参考','flag up');
}
function measurements(shot){
 const note=shot.note||'';
 if(revised)summary(shot);
 if(!shot.rows.length){
   el(app,'p',(!shot.extra&&!shot.errors?'本镜头不可测，保留人工目视对照。':'')+note,'note');return
 }
 if(note)el(app,'p',note,'note');
 const container=el(app,'div','','scroll'),t=el(container,'table'),row=el(el(t,'thead'),'tr');
 const stages=revised?['AI 参考','鼻部 V1','鼻部 V2']:['参考','调整前','调整后'];
 for(const s of ['指标','方式','单位',...stages,'绝对误差变化'])el(row,'th',s);
 const tbody=el(t,'tbody');
 for(const r of shot.rows){
  const tr=el(tbody,'tr');
  for(const text of [r.label,r.how,r.unit||'—',...r.values.map(fmt)])el(tr,'td',text);
  if(r.values.includes(null)){el(tr,'td','不可测');continue}
  const [ref,b,a]=r.values;
  el(tr,'td',...trend({before:Math.abs(b-ref),after:Math.abs(a-ref)}));
 }
}
function choose(k,v){
 if(!available(k).includes(v))v='front';
 const next='#'+k+'/'+v;
 if(location.hash!==next)location.hash=next;
}
function render(){
 const path=location.hash.slice(1).split('/');
 key=['f1','m1','both'].includes(path[0])?path[0]:'f1';
 const list=available(key);view=list.includes(path[1])?path[1]:'front';
 app.className=key==='both'?'dual':'';
 for(const id of ['#people','#angles','#columns','#app'])$(id).replaceChildren();
 for(const k of ['f1','m1','both']){
  button($('#people'),k==='both'?'男女同镜头':name(k),key===k,()=>choose(k,view)).dataset.person=k;
 }
 for(const v of main)button($('#angles'),title(v),v===view,()=>choose(key,v)).dataset.view=v;
 if(list.length>main.length){
  const menu=el($('#angles'),'select');menu.setAttribute('aria-label','其他实机镜头');
  el(menu,'option','动作与整脸回看').disabled=true;
  for(const v of list.slice(main.length)){el(menu,'option',title(v)).value=v}
  if(main.includes(view))menu.selectedIndex=0;else menu.value=view;
  menu.onchange=()=>choose(key,menu.value);
 }
 if(revised){
  const hasRef=main.includes(view);
  if(!hasRef&&(column===0||column===-2))column=-1;
  for(const k of (hasRef?[-1,-2,0,1,2]:[-1,1,2])){
   const text=k===-1?(hasRef?'三栏对照':'双栏对照'):k===-2?'只看实机':labels[k];
   button($('#columns'),text,k===column,()=>{column=k;render()}).dataset.column=k;
  }
  el($('#columns'),'small',hasRef?'误差与稳定度按原报告显示，箭头方向为 V1 → V2。':'此镜头仅回看两版实机。');
 }
 for(const id of choices(key)){
  const shot=actors[id].shots[view];
  const bar=el(app,'div','','row bar'),h=el(bar,'h2');
  el(h,'span',id.toUpperCase(),'tag');h.append(people[id]+'　/　'+title(view));
  const b=el(bar,'button','并排放大 ⤢');b.onclick=()=>show(id,view,-1);
  cards(app,id,view,column);
  if(shot.box)measurements(shot);else el(app,'p','实机回看 · 该镜头没有对应的 AI 参考，未计量。','note');
 }
 $('#info').textContent=(revised?'CURVE 单独列出，不计入原三项比例平均值。':'')+
   '逐项比较与参考的绝对偏差，沿用各指标单位，不跨项合计。取景、标记和光照可能影响读数。';
}
function sheetView(){
 document.body.className='sheet';
 $('#title').textContent=(revised?'鼻部六视图　AI · V1 · V2':'鼻部六视图')+'　/　'+name(sheet);
 document.title=$('#title').textContent;
 $('#people').remove();$('#controls').remove();
 const grid=el(app,'section','','matrix'),a=actors[sheet];
 el(grid,'span');
 for(const v of main)el(grid,'a',title(v)+' ↗','col').href='index.html#'+sheet+'/'+v;
 for(const i of [0,1,2]){
   el(grid,'div',(revised?['AI 参考','鼻部 V1','鼻部 V2']:['AI 参考','AGE 前','AGE 后'])[i],'label '+kinds[i]);
   for(const v of main)plate(grid,sheet,v,i);
 }
 function pairLine(label,curve){
   el(grid,'div',label,'label');
   for(const v of main){
     const shot=a.shots[v],pair=curve?shot.extra:shot.errors,score=shot.stability;
     const cell=el(grid,'div','','measure');
     if(!pair){cell.textContent=curve?'—':shot.extra?'无比例测量':'仅目视复核';continue}
     const [change,cls]=trend(pair);
     if(!cls){cell.textContent=change;continue}
     const unit=curve&&pair.unit?' '+pair.unit:'';
     const text=pair.before.toFixed(2)+' → '+pair.after.toFixed(2)+unit;
     el(cell,'span',text+(!revised&&Number.isFinite(score)&&score<.3?' *':''),cls);
     cell.title=(curve?pair.label:'三项比例平均绝对差')+' · '+change;
   }
 }
 pairLine('比例误差',false);
 if(revised){
   if(main.some(v=>a.shots[v].extra))pairLine('CURVE',true);
   el(grid,'div','稳定度','label');
   for(const v of main){
     const score=a.shots[v].stability,cell=el(grid,'div','','measure');
     if(Number.isFinite(score))el(cell,'span',score.toFixed(3)+(score<.3?' · 偏低':''),score<.3?'up':'');
     else cell.textContent='—';
   }
 }
 $('#info').textContent=(revised?
   'V1 → V2。比例误差为原三项平均绝对差（百分点），CURVE 另计。稳定度取报告最低值，偏低时仅作趋势参考。':
   '各列为三个比例的平均绝对差，单位为百分点，越小越接近参考。* 表示该组部分读数稳定性较低。')+
   '角度按 AGE 机位标注，AI 参考角度为近似值。点击列名查看分项。';
}
function move(){
 const bound=x=>Math.max((1-scale)/2,Math.min((scale-1)/2,x));dx=bound(dx);dy=bound(dy);
 document.querySelectorAll('#large .plate').forEach(frame=>{
   frame.firstElementChild.style.transform='translate('+dx*frame.clientWidth+'px,'+dy*frame.clientHeight+'px) scale('+scale+')';
   frame.classList.toggle('move',scale>1);
 });
 $('#zoom').textContent=Math.round(scale*100)+'%';
}
function zoom(v){scale=Math.max(1,Math.min(4,v));move()}
function show(id,v,i){
 const hasRef=actors[id].shots[v].box;
 if(i===0&&!hasRef)i=-1;
 zoomed=id;largeShot=v;index=i;
 if(!modal.open)modal.showModal();
 $('#large').replaceChildren();$('#modes').replaceChildren();
 $('#caption').textContent=name(id)+'　/　'+title(v);
 for(const j of (hasRef?[-1,0,1,2]:[-1,1,2])){
   button($('#modes'),j===-1?'并排':labels[j],j===i,()=>show(id,v,j));
 }
 cards($('#large'),id,v,i,true);zoom(1);
}
function step(n){
 const seq=sheet?main:available(key),cur=modal.open?largeShot:view;
 const v=seq[(seq.indexOf(cur)+n+seq.length)%seq.length];
 if(modal.open)show(zoomed,v,index);else if(!sheet)choose(key,v);
}
if(revised){
 $('.brand').textContent='AGE　/　HUMAN　　NOSE　02';
 $('#title').textContent='鼻部复评　AI 参考 · V1 · V2';
 document.title='AGE Human · 鼻部 V1 与 V2 对照';
}
for(const [url,label] of Object.entries(supplements)){
 const a=el($('.top .tools'),'a',label+' ↓');a.href=url;a.download=url;
}
if(sheet)sheetView();
else{
 window.onhashchange=render;
 $('#prev').onclick=()=>step(-1);$('#next').onclick=()=>step(1);
 $('#expand').onclick=()=>show(choices(key)[0],view,-1);
 render();
}
$('#close').onclick=()=>modal.close();modal.onclick=e=>{if(e.target===modal)modal.close()};
$('#plus').onclick=()=>zoom(scale+.5);$('#minus').onclick=()=>zoom(scale-.5);
$('#zoom').onclick=()=>zoom(1);$('#left').onclick=()=>step(-1);$('#right').onclick=()=>step(1);
$('#large').addEventListener('wheel',e=>{e.preventDefault();zoom(scale+(e.deltaY<0?.25:-.25))},{passive:false});
document.onkeydown=e=>{
 if(e.altKey||e.ctrlKey||e.metaKey||e.target.tagName==='SELECT')return;
 if(e.key==='ArrowLeft'||e.key==='ArrowRight'){e.preventDefault();step(e.key==='ArrowRight'?1:-1)}
};
</script></body></html>
"""


def ablation(root):
    """Compare the two actual captures registered on the very same pixels."""
    from hashlib import sha256
    report = json.loads((root/"report.json").read_text(encoding="utf8"))
    data = json.loads((root/"transfer.json").read_text(encoding="utf8"))
    rows = []
    for key in PEOPLE:
        actor = report["people"][key]
        evidence = data["people"][key]["applied_scan"]
        rows.append(f'<h2 id="{key}">{key.upper()}　{PEOPLE[key]}</h2>'
                    f'<p>外表面位移均方根 {evidence["rms_mm"]:.3f} mm　最大位移 {evidence["max_mm"]:.3f} mm</p>'
                    '<section>')
        for view in ("front","profile","low","base"):
            off = f"trials/{key}/without_scan/{key}/{view}.png"
            on = f"after/{key}/{view}.png"
            if size(root/off) != size(root/on):
                raise ValueError("Unpaired scan study")
            digest = sha256((root/off).read_bytes()).hexdigest()
            a,b = (actor["errors"][s][view] for s in ("without_scan","after"))
            label = VIEWS[view]
            rows.append(f'<article><h3>{label}</h3><div data-sha256="{digest}">'
                        f'<img alt="{label}，关闭迁移" src="{off}">'
                        f'<img alt="{label}，开启迁移" src="{on}"></div>'
                        f'比例　{a["ratio"]:.3f} → {b["ratio"]:.3f}<br>'
                        f'轮廓　{a["curve"]:.3f} → {b["curve"]:.3f}</article>')
        rows.append("</section>")
    return """<!doctype html><html lang="zh-CN"><meta charset="utf-8">
<meta name="viewport" content="width=device-width,initial-scale=1"><title>AGE · 迁移开关对照</title>
<style>
body{max-width:1520px;margin:1rem auto;padding:0 2%;font:16px/1.6 system-ui;color:#173332;background:#f7f8f6}
a{color:#006567}section{display:grid;gap:12px;grid-template-columns:repeat(auto-fit,minmax(min(100%,300px),1fr))}
h1,h2,h3,p{margin:.5em 0}article{font-variant-numeric:tabular-nums}
article div{position:relative}img{display:block;width:100%;border-radius:5px}
img+img{position:absolute;inset:0}#off:checked~main img+img{visibility:hidden}
label{cursor:pointer;position:sticky;top:0;z-index:2;background:#075957;color:white;display:inline-block;padding:7px 18px;border-radius:5px}
#off:focus-visible+label{outline:3px solid #ba590a}#off:checked+label{background:#864414}
#off:checked+label span:first-child,#off:not(:checked)+label span+span{display:none}
</style><a href="index.html">← 返回六视角对照</a><h1>真人扫描对鼻部的影响</h1>
<p>下方为同一组 AGE 参数与机位，仅切换扫描迁移。点击按钮在原位切换全部八张实机图。
数字为与 AI 参考的平均绝对差（百分点），始终按关闭 → 开启排列。位移来自模型，不能代表与参考图的真实距离。</p>
<input id="off" type="checkbox"><label for="off"><span>已开启　点击关闭</span><span>已关闭　点击开启</span></label>
<main>"""+"".join(rows)+"</main></html>"


def build(root):
    data = json.dumps(manifest(root), ensure_ascii=True, allow_nan=False).replace("<", "\\u003c")
    template = HTML.replace("__DATA__", data)
    if json.loads(data)["version"] == 2:
        (root/"scan.html").write_text(ablation(root), encoding="utf8")
        template = template.replace('<a href="report.json"', '<a href="scan.html">迁移开关对照</a><a href="report.json"')
    for key in (None, *PEOPLE):
        out = root / ((key or "index") + ".html")
        out.write_text(template.replace("__SHEET__", json.dumps(key)), encoding="utf-8")
        print(out)


if __name__ == "__main__":
    parser = argparse.ArgumentParser(description=__doc__)
    parser.add_argument("root", type=Path)
    build(parser.parse_args().root.resolve())

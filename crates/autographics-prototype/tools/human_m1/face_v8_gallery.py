"""Offline five-case V8 portrait review. Read the frozen measurements and original PNGs."""
import json
from pathlib import Path

from mv_measure import digest, read_json

KEYS = ('f1','m1','a','b','c')
POSES = ('front','left','profile','smile','open','blink')


def whole_page(root):
    root = Path(root)
    report = read_json(root/'whole.json')
    plate = root/'refs/adult-face.png'
    if report['version'] != 8 or digest(plate) != report['reference_sha256']:
        raise ValueError('Expected the original V8 whole portrait report and adult AI plate')
    studies = read_json(Path(__file__).with_name('nose_studies.at'))
    labels = dict(f1='成年女性',m1='成年男性')
    for key in KEYS:
        sample = report['people'][key]
        base = key
        if key in studies:
            base = studies[key]['actor']
            labels[key] = studies[key]['label']
        if sample['actor'] != base or sample['reference_role'] != ('adult' if key == base else 'base_only'):
            raise ValueError('Invalid full-face reference for '+key)
        for phase in ('before','after'):
            for view in POSES:
                rel = f'whole/{phase}/{key}/{view}.png'
                if digest(root/rel) != report['files_sha256'][rel]:
                    raise ValueError('Changed portrait '+rel)
    data = dict(labels=labels,people=report['people'],reference=report['reference'])
    encoded = json.dumps(data,ensure_ascii=False,allow_nan=False,separators=(',',':'))
    return PAGE.replace('__PORTRAITS__',encoded.replace('<',r'\u003c'))


PAGE = r"""<!doctype html>
<html lang="zh-CN"><head><meta charset="utf-8">
<meta name="viewport" content="width=device-width, initial-scale=1">
<title>AGE Human · V8 整脸对照</title>
<style>
:root{--ink:#132f33;--dim:#546b6e;--jade:#006a58;--line:#cfd9d5;--rust:#a9421e;--paper:#f5f7f4;--mint:#d9ece5}
*{box-sizing:border-box}
body{background:var(--paper);color:var(--ink);margin:0;font:14px/1.55 system-ui,"Microsoft YaHei",sans-serif;font-variant-numeric:tabular-nums}
main{max-width:1770px;margin:auto;padding:0 clamp(15px,2.8vw,52px) 32px}
button,a{font:inherit;color:inherit;cursor:pointer;text-decoration:none}
button{border:0;background:none;padding:0}
button:focus-visible,a:focus-visible,.scroll:focus-visible{outline:3px solid #bd6c2c;outline-offset:2px}
a:hover{text-decoration:underline;text-underline-offset:4px}
header,nav,.row,.choices,.controls,figcaption,footer,.intro{display:flex;align-items:center}
header,.row,.controls,figcaption,footer{justify-content:space-between;gap:12px}
header{padding:14px 0;border-bottom:1px solid var(--line)}
.brand{display:flex;gap:12px;align-items:center;font:bold 15px/1 system-ui;letter-spacing:.1em;white-space:nowrap}
.brand svg{width:27px;color:var(--jade)}
.brand small{font:12px monospace;color:var(--jade);border-left:1px solid var(--line);padding-left:12px}
nav{gap:clamp(12px,1.8vw,36px);flex-wrap:wrap;font-size:13px;color:var(--dim)}
nav [aria-current]{font-weight:bold;color:var(--jade)}
.row{padding:17px 0 14px;flex-wrap:wrap}
.intro{align-items:baseline;gap:14px}
h1,h2,p,figure{margin:0}
h1{font-size:clamp(24px,2vw,36px);line-height:1.3;letter-spacing:.02em}
h2{font-size:18px}
.choices{gap:4px}
.choices button{padding:7px 14px;border-radius:5px;white-space:nowrap;color:var(--dim)}
.choices button:hover{background:#e4ebe7}
.choices [aria-pressed=true],.choices [aria-pressed=true]:hover{color:white;background:var(--jade)}
#actors button{border:1px solid var(--line);padding:8px 15px}
#actors b{font:600 14px monospace;margin-right:8px}
#actors span{font-size:13px}
.controls{padding:6px 6px 6px 4px;background:#e7ede9;border-radius:7px;margin-bottom:10px;flex-wrap:wrap}
#views button:nth-child(4){margin-left:12px}
#tools{margin-left:auto;gap:2px}
#tools button{padding:6px 10px;font-size:13px}
#tools [aria-pressed=true]{background:var(--ink)}
#tools #guides{display:flex;gap:6px;align-items:center;margin-right:9px}
.hint{font-size:12px;color:var(--dim);margin-right:12px}
#panels{display:grid;grid-template-columns:repeat(3,minmax(0,1fr));gap:10px;margin:auto;max-width:min(100%,max(960px,177vh))}
#panels.action{grid-template-columns:repeat(2,minmax(0,1fr));max-width:min(100%,max(850px,122vh))}
figure{background:#293237;border-radius:7px;overflow:hidden;color:#fff}
figcaption{font-size:13px;padding:9px 14px;line-height:1.4}
figcaption a{color:#d9e4e3;font-size:12px;display:flex;gap:8px;align-items:center}
figcaption b{display:flex;align-items:center;gap:9px}
figcaption b:before{content:"";border:1px solid #d2dcd9;border-radius:50%;height:7px;width:7px}
figure.before b:before{background:#d2dcd9}
figure.after figcaption{background:#124e47}
figure.after b:before{background:#96ebc7;border-color:#96ebc7}
.viewport{position:relative;aspect-ratio:1;overflow:hidden;cursor:zoom-in;user-select:none;background:#2f2e31}
.zoom .viewport{touch-action:none;cursor:grab}
.zoom .viewport:active{cursor:grabbing}
.frame,.slot,.slot img,.slot svg{position:absolute;pointer-events:none}
.frame{inset:0;transform-origin:0 0}
.slot{overflow:hidden}
.slot img{display:block;max-width:none}
.slot svg{inset:0;width:100%;height:100%;display:none}
.marked .slot svg{display:block}
#result{font-weight:700;display:flex;align-items:baseline;gap:11px;flex-wrap:wrap;font-size:16px}
#result small{color:var(--dim);font-size:13px;font-weight:400}
#explain,p,footer{color:var(--dim);font-size:13px}
#details{display:grid;grid-template-columns:minmax(300px,.8fr) minmax(460px,1.2fr);gap:clamp(18px,4vw,64px);padding:18px 0 22px}
#explain{margin-top:9px;line-height:1.85;max-width:46em}
#explain strong{color:var(--ink)}
#explain a,footer a,td a,th a{color:var(--jade)}
.scroll{overflow:auto}
table{width:100%;border-collapse:collapse;text-align:right;font-size:13px;white-space:nowrap}
td,th{padding:6px 11px;border-bottom:1px solid var(--line)}
th:first-child{text-align:left}
th{font-weight:550}
thead{color:var(--dim);background:#e7ede9}
tbody tr:hover{background:#edf2ee}
.gain{color:var(--jade)}
.loss{color:var(--rust)}
.flat{color:var(--dim)}
#overview{border-top:1px solid var(--line);padding-top:20px}
#overview p{margin:4px 0 14px}
#overview thead tr:first-child th:not(:first-child){text-align:center}
#overview thead tr:first-child th:not(:first-child),#overview tbody td:nth-child(3n+2),#overview thead tr:last-child th:nth-child(3n+1){border-left:1px solid var(--line)}
#overview thead tr:last-child th{text-align:right}
#overview tr.active{background:var(--mint)}
#overview td,#overview th{padding:8px clamp(9px,1.2vw,19px)}
footer{margin-top:24px;flex-wrap:wrap}
footer a{margin-left:16px}
@media(max-width:1080px){
 header{align-items:flex-start;flex-direction:column}
 .row{padding:12px 0}
 .hint{display:none}
 #actors button{padding:6px 9px}
 figcaption{padding:7px 9px;font-size:12px;gap:4px}
 #panels{gap:6px}
}
@media(max-width:840px){
 #details{grid-template-columns:1fr}
 #explain{max-width:none}
 #panels:not(.action){grid-template-columns:1fr 1fr}
 .reference{grid-column:1 / 3;width:calc(50% - 3px);justify-self:center}
 .controls{gap:6px}
 #tools{margin-left:0}
 #actors{flex-wrap:wrap}
 .choices button{padding:6px 9px}
}
@media(max-width:560px){
 main{padding:0 10px 24px}
 header{gap:10px;padding:10px 0}
 nav{gap:7px 15px;font-size:12px}
 .row{gap:9px}
 #actors{width:100%;justify-content:space-between}
 #actors button{flex:1}
 #actors span{display:none}
 #actors b{margin:0}
 #views{width:100%;justify-content:space-between;gap:1px}
 #views button{padding:5px 6px;font-size:13px}
 #views button:nth-child(4){margin-left:0}
 figcaption{flex-direction:column;align-items:flex-start;padding:6px 8px}
 .reference{width:65%}
 #panels{gap:4px}
 #details{padding-top:12px}
 th,td{padding:6px 5px}
 #tools .hint{display:inline;margin-right:3px}
 #overview tr{display:grid;grid-template-columns:5em repeat(3,1fr)}
 #overview th,#overview td{padding:6px 5px;border-left:none!important}
 #overview tbody th{grid-column:1/-1;background:#e7ede9}
 #overview tbody .active th{background:#c5e1d7}
 #overview thead tr:first-child,#overview thead tr:last-child th:nth-child(n+4){display:none}
 #overview thead tr:last-child::before{content:"视角";text-align:left;padding:6px 5px}
 #overview tbody td:nth-child(3n+2){grid-column:2;position:relative}
 #overview tbody td:nth-child(3n+2)::before{position:absolute;right:100%;width:5em;text-align:left;padding-left:5px;box-sizing:border-box}
 #overview tbody td:nth-child(2)::before{content:"正 · 脸宽"}
 #overview tbody td:nth-child(5)::before{content:"斜 · 脸宽"}
 #overview tbody td:nth-child(8)::before{content:"侧 · 头高"}
 #overview table,#overview tbody,#overview thead{display:block}
}
@media(max-width:350px){
 #tools .hint{display:none}
 #views button{padding:5px 3px}
 #overview th,#overview td{padding:6px 2px}
}
</style></head><body>
<main>
<header>
<div class="brand"><svg viewBox="0 0 28 24" fill="none" stroke="currentColor" stroke-width="2.6" aria-hidden="true"><path d="M2 21 14 3l12 18H9l5-8 2 3"/></svg>AGE HUMAN<small>FACE / 08</small></div>
<nav aria-label="审阅导航"><a href="whole.html" aria-current="page">整脸</a><a href="index.html">鼻部特写</a><a href="studies.html">典型鼻型</a><a href="motion.html">表情</a><a href="lights.html">光照</a><a href="validation.html">分区验证</a><a href="calibration.html">实扫验证</a></nav>
</header>
<div class="row"><div class="intro"><h1>整脸对照</h1><span id="subject"></span></div><div class="choices" role="group" aria-label="样本" id="actors"></div></div>
<div class="controls">
<div class="choices" role="group" aria-label="机位和表情" id="views"></div>
<div class="choices" role="group" aria-label="视图选项" id="tools">
<span class="hint">点图放大，拖动联看</span>
<button id="guides" aria-pressed="false"><svg width="15" height="15" viewBox="0 0 16 16" fill="none" stroke="currentColor" aria-hidden="true"><circle cx="8" cy="8" r="5"/><path d="M8 0v5m0 6v5M0 8h5m6 0h5"/></svg>测点</button>
<button data-zoom="1" aria-pressed="true">适屏</button><button data-zoom="2" aria-pressed="false">2×</button><button data-zoom="3" aria-pressed="false">3×</button>
</div></div>
<div id="panels"></div>
<section id="details"><div aria-live="polite"><div id="result"></div><div id="explain"></div></div>
<div id="regional" class="scroll" tabindex="0" role="region" aria-label="当前视图量测"></div></section>
<section id="overview">
<h2>五组整脸误差</h2>
<p>点击样本或视角回看截图。数字为平均绝对误差，单位为对应标尺的百分点。变化取 V8 减 V7，负值表示误差减小。</p>
<div class="scroll" tabindex="0" role="region" aria-label="五组正面、斜面、侧面误差"><table>
<thead><tr><th rowspan="2" scope="col">样本与参考</th><th colspan="3" scope="colgroup">正面 · 脸宽</th><th colspan="3" scope="colgroup">斜面 · 脸宽</th><th colspan="3" scope="colgroup">侧面 · 头高</th></tr>
<tr><th>V7</th><th>V8</th><th>变化</th><th>V7</th><th>V8</th><th>变化</th><th>V7</th><th>V8</th><th>变化</th></tr></thead>
<tbody id="rows"></tbody></table></div></section>
<footer><span>AI 灰模未经相机标定。投影比例受视角影响，不能换算为真实三维距离。</span><div><a href="refs/adult-face.png">AI 参考原图 ↗</a><a href="whole.json">量测记录 ↗</a></div></footer>
<noscript>请启用 JavaScript 查看离线截图和表格。</noscript></main>
<script>
"use strict";
const {labels,people,reference}=__PORTRAITS__;
const poses={front:"正面",left:"斜面",profile:"侧面",smile:"微笑",open:"张口",blink:"眨眼"};
const names={eyes:"眼眉",nose:"鼻部",mouth:"口唇",jaw:"下颌",forehead:"前额",brow:"眉弓"};
const $=id=>document.getElementById(id);
const num=x=>x==null?"—":x.toFixed(3);
const signed=x=>x==null?"—":(x>0?"+":"")+(x!==0&&Math.abs(x)<.0005?x.toPrecision(1):num(x));
const delta=x=>'<span class="'+(x>0?"loss":x<0?"gain":"flat")+'">'+signed(x)+'</span>';
const upper=k=>k.toUpperCase();
let key,view,zoom=1,center=[.5,.5],drag=null;

function choice(group,items){
  for(const [id,name] of Object.entries(items)){
    const b=document.createElement("button");
    b.dataset.id=id;
    if(group==="actors"){
      const tag=document.createElement("b"),sub=document.createElement("span");
      tag.textContent=upper(id); sub.textContent=name;
      b.append(tag,sub); b.setAttribute("aria-label",upper(id)+" "+name);
    }else b.textContent=name;
    b.onclick=()=>navigate(group==="actors"?id:key,group==="views"?id:view);
    $(group).append(b);
  }
}
function navigate(k,v){
  const hash="#"+k+"/"+v;
  if(location.hash===hash) window.scrollTo(0,0);
  else location.hash=hash;
}
function cellRow(label,values){
  return "<tr><th scope='row'>"+label+"</th>"+values.map(v=>"<td>"+v+"</td>").join("")+"</tr>";
}
function table(cols,body){
  $("regional").innerHTML="<table><thead><tr>"+cols.map(c=>"<th scope='col'>"+c+"</th>").join("")+"</tr></thead><tbody>"+body+"</tbody></table>";
}
function overview(){
  for(const k of Object.keys(labels)){
    const obj=people[k];
    const row=$("rows").insertRow();
    row.dataset.key=k;
    const name=document.createElement("th"),link=document.createElement("a");
    name.scope="row";link.href="#"+k+"/front";
    link.textContent=upper(k)+"　"+labels[k]+(k===obj.actor?"":" · "+upper(obj.actor)+" 辅助");
    name.append(link);row.append(name);
    for(const v of ["front","left","profile"]){
      const e=obj.errors[v];
      for(const value of [num(e.before.mae_pp),num(e.after.mae_pp),delta(e.delta_pp)]){
        const a=document.createElement("a");
        a.href="#"+k+"/"+v;a.innerHTML=value;a.title=upper(k)+" · "+poses[v];
        row.insertCell().append(a);
      }
    }
  }
  $("rows").onclick=e=>{
    const a=e.target.closest("a");
    if(a&&a.hash===location.hash) window.scrollTo(0,0);
  };
}

function guide(obs,action,w,h){
  let body="";
  if(action){
    for(const {box:[x,y,r,b]} of Object.values(obs.windows)){
      body+='<rect x="'+x+'" y="'+y+'" width="'+(r-x)+'" height="'+(b-y)+'" fill="none" stroke="#90ffdd" stroke-width="2"/>';
    }
  }else if(view==="profile"){
    const path=Object.entries(obs.features).map(([i,d])=>[obs.tip[0]+d*obs.height_px,obs.top+i*obs.height_px/100]);
    body='<polyline fill="none" stroke="#90ffdd" stroke-width="'+w*.003+'" points="'+path.map(p=>p.join(",")).join(" ")+'"/>';
    body+=path.map(([x,y])=>dot(x,y,w*.002)).join("");
  }else{
    body=Object.values(obs.points).map(([x,y])=>dot(x,y,w*.004)).join("");
  }
  return '<svg viewBox="0 0 '+w+' '+h+'" aria-hidden="true">'+body+'</svg>';
}
function dot(x,y,r){
  return '<circle cx="'+x+'" cy="'+y+'" r="'+r+'" fill="#a6ffe9" stroke="#15463d" stroke-width="'+r*.35+'"/>';
}
function panel(phase,obj,action){
  const ref=phase==="reference",before=phase==="before",aux=obj.reference_role==="base_only";
  const obs=ref?reference[obj.actor][view]:action?obj.motion[phase][view]:obj.neutral[phase][view];
  const url=ref?"refs/adult-face.png":"whole/"+phase+"/"+key+"/"+view+".png";
  const title=ref?"AI 灰模 · "+upper(obj.actor)+(aux?" 辅助":""):before?"V7 · 实机":"V8 · 实机";
  const info=ref?"参考原图":action?(obs.identical_to_front?"中性帧":poses[view]):"误差 "+num(obj.errors[view][phase].mae_pp);
  let [w,h]=obj.dimensions;
  let frame="",img="width:100%;height:100%;left:0;top:0";
  if(ref){
    const [x,y,r,b]=obs.box;
    w=r-x;h=b-y;
    // Match projected head size to V7 only for display. Preserve the plate's aspect ratio.
    const base=obj.neutral.before[view],side=view==="profile";
    const anchor=o=>side?o.tip:o.points.eye_center;
    const ruler=o=>side?o.height_px:o.points.chin[1]-o.points.eye_center[1];
    const span=ruler(obs)*obj.dimensions[0]/ruler(base);
    const [left,top]=anchor(base).map((v,i)=>100*(v/obj.dimensions[i]-anchor(obs)[i]/span));
    frame="left:"+left+"%;top:"+top+"%;width:"+100*w/span+"%;height:"+100*h/span+"%";
    img="left:"+(-100*x/w)+"%;top:"+(-100*y/h)+"%;width:"+153600/w+"%;height:"+102400/h+"%";
  }else frame="inset:0";
  const fig=document.createElement("figure");
  fig.className=phase;
  fig.innerHTML='<figcaption><b>'+title+'</b><a target="_blank" rel="noopener" href="'+url+'" title="打开原始图片">'+info+' ↗</a></figcaption>'+
    '<div class="viewport"><div class="frame"><div class="slot" style="'+frame+'"><img src="'+url+'" draggable="false" alt="'+title+' '+poses[view]+'" style="'+img+'">'+
    guide(obs,action,w,h)+'</div></div></div>';
  $("panels").append(fig);
}
function measurements(obj,action){
  if(action){
    const [b,a]=["before","after"].map(phase=>obj.motion[phase][view]);
    let rows="";
    const metrics={lid_gap:"眼裂高度",lip_gap:"唇缝高度",corner_lift:"嘴角抬升",mouth_width:"嘴宽"};
    for(const [id,title] of Object.entries(metrics)){
      const x=b.delta_pp?.[id],y=a.delta_pp?.[id];
      rows+=cellRow(title,[signed(x),signed(y),signed(x==null||y==null?null:y-x)]);
    }
    table(["相对中性帧","V7","V8","差值"],rows);
    $("result").textContent=poses[view]+" · 表情幅度";
    $("explain").innerHTML="按各版中性帧脸宽计，单位为百分点。差值取 V8 减 V7，表示动作幅度变化。没有对应表情的 AI 参考。"+
      (view==="blink"&&b.identical_to_front?" <strong>V7 在该时刻仍为中性帧。</strong>":"")+
      (!a.observed||!b.observed?" “—”表示测点定位失败。":"")+
      "<br>打开测点可看眼部和嘴部的固定采样框。眼裂高度的变化不能证明眼睑完全闭合。";
    return;
  }
  const e=obj.errors[view],side=view==="profile";
  $("result").innerHTML="误差变化 "+delta(e.delta_pp)+"<small>"+(side?"头高":"脸宽")+"百分点</small>";
  let rows="";
  for(const [id,d] of Object.entries(e.region_delta_pp)){
    rows+=cellRow(id==="chin"?"下巴":names[id],[num(e.before.regions_pp[id]),num(e.after.regions_pp[id]),delta(d)]);
  }
  table(["分区误差","V7","V8","变化"],rows);
  const role=obj.reference_role==="base_only"?"<strong>仅用 "+upper(obj.actor)+" 底座辅助比较。</strong> 该鼻型没有独立的整脸参考，可另看<a href='studies.html'>鼻型专图</a>。 ":"";
  let detail=side?"从头高 20% 到 97% 逐行取 78 个水平退距，以鼻尖为横向原点。分区按高度划分。":
    "比较 13 项投影比例，按每张图的双颊间距归一化。测点来自自动定位。";
  if(view==="left"){
    detail+="<br><strong>斜面受机位影响。</strong> 与 AI 图的估计偏航差为 V7 "+e.yaw_gap_deg[0].toFixed(1)+"°、V8 "+e.yaw_gap_deg[1].toFixed(1)+"°。";
  }
  $("explain").innerHTML=role+detail+"<br>参考图按 V7 等比缩放，仅供目视对齐。点击图片标题栏右侧可看原图。";
}
function transform(){
  const r=.5/zoom;
  center=center.map(x=>Math.min(1-r,Math.max(r,x)));
  const [dx,dy]=center.map(x=>100*(.5-zoom*x));
  for(const el of document.querySelectorAll(".frame")) el.style.transform="translate("+dx+"%,"+dy+"%) scale("+zoom+")";
  $("panels").classList.toggle("zoom",zoom!==1);
  for(const b of document.querySelectorAll("[data-zoom]")) b.setAttribute("aria-pressed",+b.dataset.zoom===zoom);
}
function render(){
  const [k,v]=location.hash.slice(1).split("/");
  const old=view;
  key=Object.hasOwn(labels,k)?k:"f1";
  view=Object.hasOwn(poses,v)?v:"front";
  if(view!==old) center=focusPoint();
  for(const [group,id] of [["actors",key],["views",view]]){
    for(const b of $(group).children) b.setAttribute("aria-pressed",b.dataset.id===id);
  }
  for(const row of $("rows").children) row.classList.toggle("active",row.dataset.key===key);
  $("subject").textContent=upper(key)+" · "+labels[key];
  const obj=people[key],action=!Object.hasOwn(obj.errors,view);
  $("panels").replaceChildren();
  $("panels").classList.toggle("action",action);
  if(!action) panel("reference",obj,false);
  for(const phase of ["before","after"]) panel(phase,obj,action);
  measurements(obj,action);
  transform();
  window.scrollTo(0,0);
}
function focusPoint(){
  const x=view==="profile" ? .3 : view==="left" ? .38 : .5;
  const y=view==="profile" ? .62 : view==="open"||view==="smile" ? .74 : .52;
  return [x,y];
}
for(const b of document.querySelectorAll("[data-zoom]")){
  b.onclick=()=>{
    if(zoom===1) center=focusPoint();
    zoom=+b.dataset.zoom;
    transform();
  };
}
$("guides").onclick=()=> $("guides").setAttribute("aria-pressed",$("panels").classList.toggle("marked"));
$("panels").onpointerdown=e=>{
  const el=e.target.closest(".viewport");
  if(!el||!e.isPrimary||e.button!==0) return;
  const r=el.getBoundingClientRect();
  drag={x:e.clientX,y:e.clientY,size:r.width,origin:center,at:[(e.clientX-r.x)/r.width,(e.clientY-r.y)/r.height],moved:false};
  el.setPointerCapture(e.pointerId);
};
$("panels").onpointermove=e=>{
  if(!drag||!e.isPrimary) return;
  const dx=e.clientX-drag.x,dy=e.clientY-drag.y;
  if(Math.hypot(dx,dy)>4) drag.moved=true;
  if(drag.moved&&zoom!==1){
    center=[drag.origin[0]-dx/(zoom*drag.size),drag.origin[1]-dy/(zoom*drag.size)];
    transform();
  }
};
$("panels").onpointerup=e=>{
  if(!drag||!e.isPrimary) return;
  if(!drag.moved){
    center=drag.at;
    zoom=zoom===1?2:1;
    transform();
  }
  drag=null;
};
$("panels").onpointercancel=()=>{drag=null};
window.addEventListener("keydown",e=>{
  if(e.altKey||e.metaKey||e.ctrlKey) return;
  if(e.key==="Escape"){zoom=1;transform();return}
  if(!["ArrowLeft","ArrowRight","ArrowUp","ArrowDown"].includes(e.key)||zoom===1) return;
  e.preventDefault();
  const axis=["ArrowLeft","ArrowRight"].includes(e.key)?0:1;
  center[axis]+=["ArrowLeft","ArrowUp"].includes(e.key)?-.05:.05;
  transform();
});
window.addEventListener("hashchange",render);
choice("actors",labels);choice("views",poses);overview();render();
</script></body></html>
"""

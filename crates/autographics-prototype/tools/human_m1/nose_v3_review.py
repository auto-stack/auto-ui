"""Build the AGE V3 review site. Displays original captures and reference slots offline."""
from argparse import ArgumentParser
from hashlib import sha256
import json
import math
from pathlib import Path

from nose_review import EXTRA, HTML, PEOPLE, PHASES, VIEWS, method, size

STUDIES = ("a", "b", "c")
LIGHTS = {"left": "左侧光", "right": "右侧光", "top": "顶光"}
VARIANTS = ("detail", "param")
PANELS = {
    "people": ("成人鼻部对照", ["AI 参考", "AGE 鼻部 V2", "AGE 鼻部 V3"]),
    "studies": ("鼻型重建与参数近似", ["AI 参考", "AGE 精细模型", "AGE 参数模型"]),
    "lights": ("三向光照对照", ["", "AGE 鼻部 V2", "AGE 鼻部 V3"]),
}


def read(path):
    return json.loads(path.read_text(encoding="utf-8-sig"))


def number(value):
    if value is not None and (type(value) not in (float, int) or not math.isfinite(value)):
        raise ValueError(f"Invalid measurement: {value}")
    return value


def pair(row):
    if row is None:
        return None
    for phase in PHASES:
        value = number(row[phase])
        if value is not None and value < 0:
            raise ValueError(f"Negative MAE: {row}")
    return row


def bounds(view, lens, dimensions):
    w, h = dimensions
    j = list(VIEWS).index(lens)
    x, y = j % 3, j // 3
    box = view.get("box", [x*w//3, y*h//2, (x+1)*w//3, (y+1)*h//2])
    left, top, right, bottom = box
    if (not all(type(i) is int for i in box)
            or not 0 <= left < right <= w or not 0 <= top < bottom <= h):
        raise ValueError(f"Bad {lens} reference bounds: {box}")
    return box


def shot_data(view, files, box=None):
    fields = ("reference", *PHASES) if box else PHASES
    rows = [dict(label=m["label"], unit=m.get("unit") or "", how=method(m, method(view)),
                 values=[number(m.get(k)) for k in fields]) for m in view.get("metrics", [])]
    return dict(box=box, files=files, rows=rows, note=view.get("note") or "",
                errors=pair(view.get("ratio_mae")), extra=pair(view.get("extra_mae")),
                stability=number(view.get("min_stability")))


def manifest(root, report, kind):
    """Resolve only known filenames. The digest catches stale pages when packaging."""
    if report["version"] != 3:
        raise ValueError("Expected a V3 nose report")
    study = kind == "studies"
    lights = kind == "lights"
    keys = STUDIES if study else PEOPLE
    views = LIGHTS if lights else VIEWS
    extra = EXTRA if kind == "people" else {}
    variants = VARIANTS if study else PHASES
    people, actors = {}, {}
    inputs = sha256()

    def check(name):
        path = root/name
        inputs.update(name.encode("utf8"))
        inputs.update(sha256(path.read_bytes()).digest())
        return size(path)

    for key in keys:
        item = report.get("lights", {}).get(key, {}) if lights else report[kind][key]
        people[key] = item.get("label", "鼻型样本") if study else PEOPLE[key]
        who = dict(shots={}, summary=[])
        actors[key] = who
        if not lights:
            plate = ("studies" if study else "refs") + "/" + key + ".png"
            who.update(plate=plate, size=check(plate))
            who["summary"] = [dict(label=m["label"], unit=m.get("unit") or "", value=number(m.get("value")))
                              for m in item.get("summary", [])]
        for lens in views | extra:
            base = "" if kind == "people" else kind+"/"
            files = [f"{base}{v}/{key}/{lens}.png" for v in variants]
            if check(files[0]) != check(files[1]):
                raise ValueError(f"Unpaired dimensions: {files}")
            if lights:
                view = item.get(lens, {})
            else:
                view = {} if lens in extra else item["views"][lens]
            box = bounds(view, lens, who["size"]) if not lights and lens in views else None
            who["shots"][lens] = shot_data(view, files, box)

    title, columns = PANELS[kind]
    return dict(kind=kind, heading=title, labels=columns, people=people, actors=actors,
                views=views, extras=extra, image_sha256=inputs.hexdigest())


def shared(start, stop):
    """Reuse the frozen V2 viewer's layout, synchronized zoom and image-slot renderer."""
    i = HTML.index(start)
    return HTML[i:HTML.index(stop, i)]


# The three pages share one controller. No local fetch(), canvas copies, CDN or server.
HEADER = shared("<!doctype html>", "<script>").replace(
    'NOSE　01', 'NOSE　03').replace(
    '<a href="report.json"',
    '<a href="studies.html">精细鼻型</a><a href="lights.html">三向光照</a><a href="report.json"')
HEADER = HEADER.replace("</style>", """
.top a[aria-current]{color:var(--jade);font-weight:680;text-decoration-thickness:2px}
.sheet-mode{overflow-x:auto;padding-bottom:4px}
.values{margin:8px 0 14px}.values strong{color:var(--jade)}
.light-grid{display:grid;grid-template-columns:repeat(3,minmax(0,1fr));gap:12px}
.light-grid .cards{grid-template-columns:1fr;gap:6px}
.light-grid .plate{height:min(31vh,30vw)}
.light-grid h3{font-size:14px;margin:0 0 5px}
.light-grid .scroll td,.light-grid .scroll th{padding:5px;font-size:12px}
main .light-grid .cards .plate{min-height:140px}
@media(max-width:760px){
 .light-grid{grid-template-columns:1fr}
 .light-grid .cards{grid-template-columns:repeat(2,minmax(0,1fr))}
 .light-grid .cards .plate{height:47vw}
}
@media(max-width:420px){#columns small{margin-left:0}.bar button{padding:4px}}
</style>""")

SCRIPT = r"""
<script>
'use strict';
const {kind,actors,people,views,extras,heading,labels}=__DATA__;
const sheet=__SHEET__;
const study=kind==='studies', lights=kind==='lights';
const $=s=>document.querySelector(s),app=$('#app'),modal=$('#modal');
const kinds=['ai','past','current'],main=Object.keys(views),ids=Object.keys(actors);
const name=k=>k.toUpperCase()+'　'+people[k],title=v=>views[v]||extras[v];
const choices=k=>k==='both'?ids:[k],available=()=>main.concat(Object.keys(extras));
let key=ids[0],view=main[0],zoomed,largeShot,index,scale=1,dx=0,dy=0,column=-1;
""" + shared('function el(', 'function measurements(') + r"""
function measures(node,shot){
 if(shot.box)summary(shot);
 const note=shot.note||(!shot.rows.length&&shot.box&&!shot.extra&&!shot.errors?'该视角仅供目视对照。':'');
 if(note)el(node,'p',note,'note');
 if(!shot.rows.length)return;
 const table=el(el(node,'div','','scroll'),'table'),row=el(el(table,'thead'),'tr');
 const columns=lights?['指标','单位','V2','V3']:['指标','方式','单位',...labels,'绝对误差变化'];
 for(const s of columns)el(row,'th',s);
 const tbody=el(table,'tbody');
 for(const r of shot.rows){
   const tr=el(tbody,'tr');
   el(tr,'td',r.label);
   if(!lights)el(tr,'td',r.how);
   el(tr,'td',r.unit||'—');
   for(const value of r.values)el(tr,'td',fmt(value));
   if(lights)continue;
   if(r.values.includes(null)){el(tr,'td','不可测');continue}
   const [ref,b,a]=r.values;
   el(tr,'td',...trend({before:Math.abs(b-ref),after:Math.abs(a-ref)}));
 }
}
function values(id){
 const entries=actors[id].summary;
 if(!entries.length)return;
 const grid=el(app,'div','','numbers values');
 for(const m of entries){
   const pane=el(grid,'div');
   el(pane,'small',m.label+(m.unit?' · '+m.unit:''));
   el(pane,'strong',fmt(m.value));
 }
}
function matrix(id){
 const grid=el(el(app,'div','','sheet-mode'),'section','','matrix');
 el(grid,'span');
 for(const v of main)el(grid,'a',title(v)+' ↗','col').href=(study?'studies':'index')+'.html#'+id+'/'+v;
 for(const i of [0,1,2]){
   el(grid,'div',labels[i].replace('AGE ',''),'label '+kinds[i]);
   for(const v of main)plate(grid,id,v,i);
 }
 for(const [metric,label] of [['errors','比例误差'],['extra','轮廓误差'],['stability','稳定度']]){
   if(!main.some(v=>actors[id].shots[v][metric]!=null))continue;
   el(grid,'div',label,'label');
   for(const v of main){
     const shot=actors[id].shots[v],m=shot[metric];
     const cell=el(grid,'div','','measure');
     if(m==null){cell.textContent=shot.rows.length?'—':'仅目视';continue}
     if(metric==='stability'){el(cell,'span',m.toFixed(3),m<.3?'up':'');continue}
     const [change,cls]=trend(m);
     if(!cls){cell.textContent=change;continue}
     const text=m.before.toFixed(2)+' → '+m.after.toFixed(2);
     el(cell,'span',text,cls);
     cell.title=(m.label||'三项比例平均绝对差')+' · '+change+' '+(m.unit||'百分点');
   }
 }
}
function comparison(id){
 const bar=el(app,'div','','row bar'),h=el(bar,'h2');
 el(h,'span',id.toUpperCase(),'tag');h.append(people[id]+'　/　'+(view==='all'?(lights?'三向光照':'六视图'):title(view)));
 const b=el(bar,'button','并排放大 ⤢');b.onclick=()=>show(id,view==='all'?main[0]:view,-1);
 if(view==='all'&&lights){
   const grid=el(app,'div','','light-grid');
   for(const v of main){
     const pane=el(grid,'section');
     el(pane,'h3',title(v));
     cards(pane,id,v);measures(pane,actors[id].shots[v]);
   }
 }else if(view==='all'){
   matrix(id);
 }else{
   cards(app,id,view,column);
   const shot=actors[id].shots[view];
   if(shot.box||lights)measures(app,shot);
   else el(app,'p','实机回看 · 该镜头没有对应的 AI 参考。','note');
 }
 values(id);
}
function choose(k,v){location.hash=k+'/'+v}
function render(){
 const [id,v]=location.hash.slice(1).split('/');
 key=[...ids,'both'].includes(id)?id:ids[0];
 view=[...available(),'all'].includes(v)?v:lights?'all':main[0];
 app.className=key==='both'?'dual':'';
 for(const id of ['#people','#angles','#columns','#app'])$(id).replaceChildren();
 for(const k of [...ids,'both']){
   const caption=k==='both'?(study?'全部样本':'男女同镜头'):name(k);
   button($('#people'),caption,key===k,()=>choose(k,view)).dataset.person=k;
 }
 for(const v of ['all',...main]){
   const caption=v==='all'?(lights?'三向总览':'六视图'):title(v);
   button($('#angles'),caption,v===view,()=>choose(key,v)).dataset.view=v;
 }
 if(Object.keys(extras).length){
   const menu=el($('#angles'),'select');menu.setAttribute('aria-label','其他实机镜头');
   el(menu,'option','动作与整脸回看').disabled=true;
   for(const v of Object.keys(extras))el(menu,'option',title(v)).value=v;
   if(Object.hasOwn(extras,view))menu.value=view;else menu.selectedIndex=0;
   menu.onchange=()=>choose(key,menu.value);
 }
 const ref=!lights&&main.includes(view);
 if(!ref&&(column===0||column===-2))column=-1;
 if(view!=='all'){
   for(const k of (ref?[-1,-2,0,1,2]:[-1,1,2])){
     const text=k===-1?(ref?'三栏对照':'双栏对照'):k===-2?'只看实机':labels[k];
     button($('#columns'),text,k===column,()=>{column=k;render()}).dataset.column=k;
   }
 }
 el($('#columns'),'small',lights?'比较鼻翼下缘、鼻孔内壁及高光随灯位的变化。':
   study?'箭头按精细模型 → 参数模型排列。两列图像误差分别对照 AI 参考。':
   '箭头按 V2 → V3 排列。两列图像误差分别对照原 AI 参考。');
 for(const id of choices(key))comparison(id);
}
function start(){
 const here=sheet?sheet+'.html':kind==='people'?'index.html':kind+'.html';
 document.querySelector('.top a[href="'+here+'"]').setAttribute('aria-current','page');
 $('#title').textContent=sheet?'鼻部六视图　AI · V2 · V3　/　'+name(sheet):heading;
 document.title='AGE Human · '+$('#title').textContent;
 $('#info').textContent=lights?'三向光照用于观察同一角色在不同光向下的响应。请分别比较各方向的亮度与阴影。':
   (study?'精细 → 参数。三维偏差以重建模型为基准。':'V2 → V3。')+
   '比例与轮廓误差分开计算，单位为百分点。稳定度偏低时只作趋势参考。AI 图中的镜头角度为近似值。';
 if(sheet){
   document.body.className='sheet';
   $('#people').remove();$('#controls').remove();matrix(sheet);return;
 }
 window.onhashchange=render;
 $('#prev').onclick=()=>step(-1);$('#next').onclick=()=>step(1);
 $('#expand').onclick=()=>show(choices(key)[0],view==='all'?main[0]:view,-1);
 render();
}
""" + shared("function move()", "function step(n)") + r"""
function step(n){
 const seq=sheet?main:available(),cur=modal.open?largeShot:view;
 const i=cur==='all'?(n<0?0:-1):seq.indexOf(cur);
 const v=seq[(i+n+seq.length)%seq.length];
 if(modal.open)show(zoomed,v,index);else if(!sheet)choose(key,v);
}
start();
""" + HTML[HTML.index("$('#close').onclick="):]


def pages(root):
    report = read(root/"report.json")
    for kind in PANELS:
        data = json.dumps(manifest(root, report, kind), ensure_ascii=True, allow_nan=False)
        names = {"index": None, **{k:k for k in PEOPLE}} if kind == "people" else {kind:None}
        for name, sheet in names.items():
            script = SCRIPT.replace("__SHEET__", json.dumps(sheet))
            yield name+".html", HEADER + script.replace("__DATA__", data.replace("<", "\\u003c"))


def build(root):
    for name, text in dict(pages(root)).items():
        (root/name).write_text(text, encoding="utf8")
        print(root/name)


if __name__ == "__main__":
    parser = ArgumentParser(description=__doc__)
    parser.add_argument("root", type=Path)
    build(parser.parse_args().root.resolve())

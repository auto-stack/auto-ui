"""Generate an offline, read-only comparison of AGE M1 renders and their AI reference plates."""
import argparse
import json
import math
from pathlib import Path
from struct import unpack
from urllib.parse import quote

ACTORS = ("f1", "m1", "f2", "m2", "c1", "c2", "s1", "s2")
HEAD = {"face": "正脸", "profile": "纯侧脸", "oblique": "固定 45°", "matched": "同向补拍"}
BODY = {"front": "全身正面", "side": "全身侧面", "back": "全身背面"}
EXTRA = {
    "talk": "张口", "open45": "张口 45°", "openprofile": "张口侧面",
    "quarter": "全身 45°", "rear": "后脑", "high": "俯视", "low": "仰视",
    "turn": "转头", "both": "转头并张口", "expression": "表情", "gaze": "视线", "reset": "复位",
}


def plate(root, row):
    """Reference the original pixels by coordinates. Never write derived images."""
    path = Path(row["src"])
    if len(path.parts) != 2 or path.parts[0] != "refs" or path.suffix.lower() != ".png":
        raise ValueError(f"Expected a local refs/*.png path, got {path}")
    if not (root / path).is_file():
        return None
    with (root / path).open("rb") as stream:
        signature, width, height = unpack(">16sII", stream.read(24))
    if signature != b"\x89PNG\r\n\x1a\n\x00\x00\x00\rIHDR":
        raise ValueError(f"Bad PNG header in {path}")
    x0, y0, x1, y1 = row["box"]
    if (not all(type(v) is int for v in row["box"]) or
            not (0 <= x0 < x1 <= width and 0 <= y0 < y1 <= height)):
        raise ValueError(f"Reference slot outside {path}: {row['box']}")
    return dict(url=quote(path.as_posix()), size=[width, height], box=row["box"])


def anchors(name, source, camera, ref, report):
    """Display-only registration. Use the same units as the measurement, including SSAA masks."""
    if not ref or not source.get("observations") or not report:
        return []
    obs = source["observations"]
    view = "oblique" if name == "matched" else name
    samples = [obs["reference"][view]]
    for phase in ("before", "after"):
        samples.append(camera["measurements"][phase] if name == "matched" else obs[phase][view])
    x, y, r, b = ref["box"]
    result = []
    for i, sample in enumerate(samples):
        if not sample.get("ok"):
            return []
        facial = view in ("face", "oblique")
        w, h = report["size" if facial else "mask_size"] if i else (r-x, b-y)
        if facial:
            cx, cy = sample["points"]["eye_center"]
            unit = sample["width_px"]
        else:
            cx = sample["nose"][0] if view=="profile" else sample["center_px"]
            cy = sample["top"]
            unit = sample["height_px"]
        result.append([cx/unit, cy/unit, w/unit, h/unit])
    return result


def manifest(root):
    report = json.loads((root / "fit-report.json").read_text(encoding="utf-8-sig"))
    people = report["people"]
    camera = root / "matched/angles.json"
    aligned = json.loads(camera.read_text(encoding="utf-8")) if camera.is_file() else {}
    from mv_evaluate import LABELS
    result = []
    for key in ACTORS:
        source = people.get(key, {})
        path = root / key / "report.json"
        report_data = json.loads(path.read_text(encoding="utf-8")) if path.is_file() else None
        views = []
        for name, title in (HEAD | BODY | EXTRA).items():
            row = source.get("views", {}).get(name) or {}
            files = [f"../revision2/{key}/{name}.png", f"{key}/{name}.png"]
            if name == "matched":
                if key not in aligned:
                    continue
                m = aligned[key]
                files = [f"matched/{tag}/{key}/matched.png" for tag in ("before","after")]
                note = (f'两版相机方位均为 {m["azimuth_deg"]:+.1f}°。检测到的参考、拟合前、拟合后偏航角依次为 '
                        f'{m["target_yaw"]:+.1f}°、{m["before_yaw"]:+.1f}°、{m["after_yaw"]:+.1f}°。只检查视角影响。')
                row = {**source["views"]["oblique"], **m["metric"], "role": "calibration", "note": note}
            files = [path if (root / path).is_file() else None for path in files]
            if not row and not all(files):
                continue
            role = row.get("role", "review")
            before, after, n = row.get("before"), row.get("after"), row.get("n", 0)
            valid = all(type(x) in (float, int) and math.isfinite(x) and x >= 0
                        for x in (before, after))
            if (role not in ("fit", "holdout", "review", "calibration") or type(n) is not int or
                    not ((n == 0 and before is after is None) or (n > 0 and valid))):
                raise ValueError(f"Inconsistent metric or role for {key}/{name}")
            region = "head" if name in HEAD else "body" if name in BODY else "other"
            ref = plate(root, row) if row.get("src") and row.get("box") else None
            views.append(dict(id=name, title=title, region=region, role=role, before=before,
                              after=after, n=n, note=row.get("note"), ref=ref, files=files,
                              anchors=anchors(name, source, aligned.get(key), ref, report_data),
                              measurements={LABELS[k]: v for k,v in row.get("values",{}).items()},
                              missing=[LABELS[k] for k in row.get("missing",[])]))
        if views:
            result.append(dict(id=key, label=source.get("label", ""), views=views,
                               parameters=source.get("parameters") or {}))
    if not result:
        raise ValueError("No reviewable views found")
    return {"actors": result, "aggregate": report.get("aggregate",{}), "credits": (root / "CREDITS.md").is_file()}


HTML = r"""<!doctype html>
<html lang="zh-CN">
<head>
<meta charset="utf-8">
<meta name="viewport" content="width=device-width,initial-scale=1">
<title>AGE Human　多视角拟合复评</title>
<style>
:root{--ink:#193332;--gray:#536563;--line:#d4dbd7;--paper:#f5f6f3;--teal:#076b65;--rust:#9b421e;--up:#a13523}
*{box-sizing:border-box}
body{margin:0;background:var(--paper);color:var(--ink);font:15px/1.6 system-ui,"Microsoft YaHei",sans-serif;font-variant-numeric:tabular-nums}
button,a{font:inherit;color:inherit;cursor:pointer}button{border:0;border-radius:6px;background:none;padding:7px 12px}
button:hover{background:#e3eae6}a{text-underline-offset:4px}button:focus-visible,a:focus-visible,summary:focus-visible{outline:3px solid #d28436;outline-offset:2px}
h1,h2,h3,p,figure{margin:0}h1{font-size:clamp(25px,2vw,38px);font-weight:650;letter-spacing:.045em}
h2{font-size:22px}h3{font-size:15px;font-weight:600}
p,small{font-size:13px;color:var(--gray)}small{display:block}
main{margin:auto;max-width:1800px;padding:0 clamp(14px,3.25vw,55px) 36px}
.flex,.row,.sets,.tabs,.levels{display:flex;align-items:center;gap:8px;flex-wrap:wrap}
.row{justify-content:space-between}.mast{padding-top:12px;border-top:4px solid var(--ink)}
.brand{font-size:11px;letter-spacing:.19em;font-weight:680;color:var(--teal)}
.links{font-size:13px;gap:18px;color:var(--gray)}
header{padding:6px 0 12px}
.ghost{border:1px solid #cbd5d0;background:white;font-size:14px}
#people{display:grid;grid-template-columns:repeat(8,minmax(0,1fr));gap:6px}
#people button{font-size:13px;border:1px solid var(--line);padding:7px 2px}
#people b{font-family:Georgia,serif;font-size:16px;font-weight:500;margin-right:9px}
#people button[aria-pressed=true],button.primary{background:var(--ink);border-color:var(--ink);color:white}
button.primary:hover{background:#33524d}
#angles{border-bottom:1px solid var(--line);margin-bottom:12px;gap:16px;padding:10px 0}
.tabs{gap:2px}.tabs>span,.levels>span{color:var(--gray);font-size:12px;margin-right:4px}
.tabs button{font-size:14px;padding:5px 10px}.tabs button[aria-pressed=true]{color:#075a53;background:#dceae4;font-weight:620}
#more{max-width:155px;border:1px solid var(--line);padding:5px 8px;font:inherit;font-size:13px;background:transparent;color:var(--ink);border-radius:5px}
#more.selected{border-color:var(--teal);color:#075a53;background:#dceae4}
#status{padding-bottom:12px;min-height:46px}
#who{font-size:17px;font-weight:650;letter-spacing:.025em}
.pill{font-weight:600;border-radius:4px;font-size:12px;padding:3px 8px}
.fit{background:#e2eae6;color:#245849}
.holdout{background:#ede7f8;color:#613fa0}
.calibration{background:#fff3d6;color:#755321}
.review{background:#e7e9e8;color:#596566}
#change{font-size:14px;font-weight:600}
.good{color:var(--teal)}.bad{color:var(--up)}.even{color:#715b29}
.grid{display:grid;grid-template-columns:repeat(3,minmax(0,1fr));gap:clamp(8px,1.2vw,20px)}
figure{min-width:0;border-radius:9px;overflow:hidden;background:white;border:1px solid var(--line)}
figcaption{padding:10px 14px;min-height:48px}
figcaption strong{font-size:19px;font-weight:650}
figcaption a{font-size:13px}
.ref h3,.ref a{color:var(--rust)}.ref figcaption{background:#fff7e9}
.after{border-color:#77a79b}.after h3{color:var(--teal)}
.plate{position:relative;display:grid;grid-template:minmax(0,1fr)/minmax(0,1fr);place-items:center;container-type:size;background:#e5e9e7;height:clamp(315px,49vh,690px);overflow:hidden}
.plate>img,.window{display:block;min-width:0;min-height:0;width:100%;height:100%;object-fit:contain}
.plate>button{position:absolute;inset:0;background:none;cursor:zoom-in}
.plate>button:focus-visible{outline-offset:-4px}
.window{position:relative;overflow:hidden;width:min(100cqw,calc(100cqh * var(--ratio)));aspect-ratio:var(--ratio);height:auto}
.registered{position:absolute;inset:0;overflow:hidden}
.registered>img,.registered>.window{display:block;position:absolute;max-width:none;max-height:none}
#register{font-size:14px;color:var(--teal);cursor:pointer}
#align{accent-color:var(--teal)}
.window img{position:absolute;display:block;max-width:none}
.plate img{user-select:none;-webkit-user-drag:none}
.plate .empty{color:var(--gray);text-align:center;padding:20px;font-size:14px}
#lower{align-items:flex-start;margin:12px 0 18px}
#lower p:first-child{color:var(--ink)}#lower p{max-width:900px}
#note{font-size:14px;white-space:pre-wrap;overflow-wrap:anywhere}#note:empty{display:none}
details{border-block:1px solid var(--line);padding:10px 0;font-size:13px}
summary{cursor:pointer;font-weight:600}
#params{font:13px/1.7 ui-monospace,monospace;white-space:pre-wrap;overflow-wrap:anywhere}
#overview{margin-top:28px;scroll-margin-top:12px;padding:14px 12px}
#overview p{margin:3px 0 10px}
#sheet{display:grid;grid-template-columns:repeat(2,minmax(0,1fr));gap:14px 20px}
#sheet article{min-width:0}
#sheet .grid{gap:4px;grid-template-columns:repeat(3,minmax(0,1fr))}
#sheet figure{border-radius:5px;grid-column:auto}
#sheet figcaption{display:flex;padding:3px 7px;min-height:25px}
#sheet figcaption :is(h3,strong,a){font-size:12px}
#sheet .plate{height:clamp(154px,14vw,248px)}
#sheet button{padding:1px 0;font-size:14px;font-weight:650}
#sheet .plate>button{cursor:zoom-in}
@media(max-width:990px){#sheet{grid-template-columns:1fr}#sheet .plate{height:28vw}#sheet figcaption :is(a,strong){display:none}#sheet .ref .plate{height:28vw}}
#summary{margin-top:32px;scroll-margin-top:12px}
#summary p{margin:5px 0 11px}
.scroll{overflow-x:auto;background:white;border:1px solid var(--line);border-radius:9px}
table{width:100%;border-collapse:collapse;white-space:nowrap;text-align:left}
th,td{padding:8px 11px;font-size:14px;border-bottom:1px solid #e2e6e2}
th{font-weight:630;background:#edf1ee}th.holdout{background:#eeeaf6}
td:first-child,th:first-child{position:sticky;left:0;z-index:1}
td:first-child{background:white}tr:last-child td{border:0}
td button{padding:4px 7px;text-align:left;line-height:1.5}td button:hover{background:#edf3ef}
td:first-child button{font-weight:550}
td small{font-size:12px}
footer{padding-top:14px;font-size:13px;color:var(--gray)}
dialog{width:min(97vw,2600px);max-width:97vw;max-height:97dvh;border:none;border-radius:10px;padding:0;background:#132322;color:white}
dialog::backdrop{background:#0e1514e6}
dialog .row{padding:8px 12px}
dialog .flex{gap:4px}
dialog button{padding:4px 10px}dialog button:hover,dialog button[aria-pressed=true]{background:#476760}
dialog button:disabled{opacity:.4;cursor:default}
dialog #large{gap:1px;overflow:hidden}
dialog figure{border:0;border-radius:0;background:#203634}dialog figure h3{color:white!important}
dialog .ref figcaption{background:#3e3127}dialog .ref a{color:#ffdfc5}
dialog .plate{height:calc(96dvh - 133px);background:#142726}
dialog .plate.drag{cursor:grab;touch-action:none}dialog .plate.drag:active{cursor:grabbing}
dialog .plate .empty{color:#d3e1dc}
dialog .solo{grid-template-columns:minmax(0,1fr)}
#hint{font-size:12px;color:#c4d4cf}
@media(max-width:1120px){#angles{gap:6px}.tabs button{padding:5px 8px}#people{grid-template-columns:repeat(4,1fr)}figcaption{padding:8px 10px}.plate{height:clamp(230px,38vw,440px)}#lower{display:block}}
@media(max-width:720px){.mast{gap:6px}.links{gap:10px}.brand{letter-spacing:.1em}#people button{font-size:12px}
#people b{display:block;margin:0}#people{gap:4px}
#angles{gap:4px}#who{font-size:15px}.tabs button{font-size:13px;padding:5px 7px}
main .grid{grid-template-columns:repeat(2,minmax(0,1fr))}main .ref{grid-column:1/-1}
main .ref .plate{height:31vh}main .plate{height:clamp(195px,55vw,330px)}
figcaption h3{font-size:13px}figcaption strong{font-size:15px}figcaption.row{gap:3px}
dialog .plate{height:calc(95dvh - 245px)}
dialog .plate:not(.solo .plate){height:45vw}
dialog .row{padding:6px;gap:3px}dialog button{padding:5px 7px;font-size:13px}
dialog figcaption.row{min-height:62px;display:block}
dialog #hint{display:none}th,td{font-size:13px;padding:7px}td:first-child button{max-width:69px;white-space:normal}
}
</style></head>
<body><main id="top">
<div class="row mast">
<span class="brand">AGE / HUMAN　M1</span>
<nav class="flex links"><a href="#overview" id="jump">八人同镜头 ↓</a><a href="#summary">误差汇总 ↓</a><a href="fit-report.json" target="_blank" rel="noopener">数据报告 ↗</a></nav>
</div>
<header class="row">
<h1>多视角拟合复评</h1>
<div class="flex"><label id="register"><input type="checkbox" id="align" checked> 同标尺对齐</label><button id="prev" class="ghost" aria-label="上一镜头">←</button>
<button id="next" class="ghost" aria-label="下一镜头">→</button>
<button id="expand" class="primary">放大对照　⤢</button></div>
</header>
<nav id="people" aria-label="人物"></nav>
<div class="sets" id="angles"></div>
<section id="status" class="row" aria-live="polite">
<div class="flex"><span id="who"></span><span id="role" class="pill"></span></div>
<div class="flex"><small id="count"></small><span id="change"></span></div>
</section>
<section class="grid" id="compare"></section>
<div id="lower" class="row">
<div><p id="note"></p><p id="units"></p></div>
<p id="explain">点击图片查看细节，左右键切换镜头。原图完整保留。</p>
</div>
<details id="features"><summary>逐项对照 · 归一化投影比例</summary>
<div class="scroll"><table><thead><tr><th>观测项</th><th>AI 参考</th><th>AGE 拟合前</th><th>AGE 拟合后</th><th>拟合后 − 参考（百分点）</th></tr></thead><tbody></tbody></table></div>
<p id="missing"></p></details>
<details id="controls"><summary>查看当前人物拟合参数</summary><pre id="params"></pre></details>
<section id="overview">
<div class="row"><h2 id="sheetTitle"></h2><a href="#top">返回对照 ↑</a></div>
<p>每组从左到右依次为 AI 参考、AGE 拟合前、AGE 拟合后。点击人物进入细看。</p>
<div id="sheet"></div>
</section>
<section id="summary">
<div class="row"><h2>误差汇总</h2><a href="#top">返回对照 ↑</a></div>
<p>各格显示拟合前 → 拟合后。只对两版都可测的同类镜头等权平均，变化量用百分点表示。头面与体型采用不同尺度，分开判断。点击数据格可回看该组首个镜头。</p>
<div class="scroll"><table><thead><tr><th>人物</th><th>头面 · 拟合</th><th class="holdout">头面 · 留出</th>
<th>体型 · 拟合</th><th class="holdout">体型 · 留出</th></tr></thead><tbody></tbody></table></div>
<p>斜脸和背面为留出镜头，未参与拟合。补拍、缺失的观测和动作不计入均值。误差越低表示该组测量更接近参考，仍需人工检查解剖结构、动作和视觉效果。</p>
</section>
<footer class="row"><span>AGE 实机　/　拟合前取自 revision2，拟合后取自本轮。</span>
<a id="credits" href="CREDITS.md" target="_blank" rel="noopener">模型署名与来源</a></footer>
</main>
<dialog aria-label="放大对照">
<div class="row"><strong id="largeTitle"></strong><div class="flex" id="modes"></div>
<div class="flex"><button id="minus" aria-label="缩小">−</button><button id="zoom" title="重置缩放">100%</button>
<button id="plus" aria-label="放大">＋</button><button id="close">关闭 ×</button></div></div>
<div id="large" class="grid"></div>
<div class="row"><button id="left">← 上一镜头</button><span id="hint">滚轮同步缩放，拖动平移，点击百分比复位</span><button id="right">下一镜头 →</button></div>
</dialog>
<script>
'use strict';
const {actors,aggregate,credits}=__DATA__;
const $=s=>document.querySelector(s),modal=$('dialog');
const roles={fit:'参与拟合',holdout:'留出 · 未参与拟合',review:'仅回看',calibration:'调整相机 · 不计入汇总'};
const captions=['AI 参考','AGE 拟合前','AGE 拟合后'];
let actor=actors[0], shot=actor.views[0], mode=-1, scale=1, dx=0, dy=0;
const name=a=>a.id.toUpperCase()+'　'+a.label;
function add(parent,tag,text='',cls=''){
 const node=document.createElement(tag);node.textContent=text;
 if(cls)node.className=cls;parent.append(node);return node;
}
function tab(parent,text,active,fn){
 const b=add(parent,'button',text);b.setAttribute('aria-pressed',active);b.onclick=fn;return b;
}
function metric(x){return x===null?'未测':x.toFixed(3)+'%'}
function delta(e,b,a){
 e.className='';
 if(b===null||a===null){e.textContent='暂无可比读数';return}
 const d=a-b,v=Math.abs(d);
 e.className=d>0?'bad':d<0?'good':'even';
 e.textContent=d===0?'误差持平':(d>0?'误差上升 ':'误差下降 ')+(v<.005?'不足 0.005':v.toFixed(2))+' 个百分点';
}
function makePlate(target,i,large,shot,person){
 const fig=add(target,'figure','',['ref','before','after'][i]);
 const cap=add(fig,'figcaption','','row');
 add(cap,'h3',captions[i]);
 const frame=add(fig,'div','','plate'), src=i===0?shot.ref?.url:shot.files[i-1];
 if(i===0&&src){
   const a=add(cap,'a','完整参考 ↗'); a.href=src;a.target='_blank';a.rel='noopener';
 }else if(i!==0&&shot.role!=='review'){
   add(cap,'strong',metric(i===1?shot.before:shot.after));
 }
 if(!src){add(frame,'span',i===0?'该镜头无参考图':'该版本缺少镜头','empty');return}
 let slot=frame;
 if(i===0){
   const {size:[w,h],box:[x,y,r,b]}=shot.ref;
   slot=add(frame,'div','','window');
   slot.style.setProperty('--ratio',(r-x)/(b-y));
   const img=add(slot,'img');img.src=src;img.alt='参考图局部，'+shot.title;
   Object.assign(img.style,{width:100*w/(r-x)+'%',height:100*h/(b-y)+'%',left:-100*x/(r-x)+'%',top:-100*y/(b-y)+'%'});
 }else{
   const img=add(frame,'img');img.alt=name(person)+'，'+captions[i]+'，'+shot.title;img.src=src;
 }
 if($('#align').checked&&shot.anchors.length){
   const [x,y,w,h]=shot.anchors[i],side=shot.id==='profile',body=shot.region==='body';
   const unit=body?'min(134cqw,91cqh)':side?'min(81cqw,74cqh)':shot.id==='face'?'min(56cqw,49cqh)':'min(42cqw,39cqh)';
   const box=frame.firstElementChild,wrapper=add(frame,'div','','registered');
   wrapper.append(box);
   const offset=side?'25%':'50%',baseline=body?'4%':side?'6%':'43%';
   Object.assign(box.style,{width:'calc('+w+' * '+unit+')',height:'calc('+h+' * '+unit+')',
     left:'calc('+offset+' - '+x+' * '+unit+')',top:'calc('+baseline+' - '+y+' * '+unit+')'});
 }
 if(!large){
   const b=add(frame,'button');b.setAttribute('aria-label','放大'+captions[i]);b.onclick=()=>{if(actor!==person)select(person,shot);openModal(i)};
 }else{
   let start;
   frame.onpointerdown=e=>{
     if(scale<=1)return;
     frame.setPointerCapture(e.pointerId);start=[e.clientX,e.clientY,dx,dy];
   };
   frame.onpointermove=e=>{
     if(!start)return;dx=start[2]+(e.clientX-start[0])/frame.clientWidth;
     dy=start[3]+(e.clientY-start[1])/frame.clientHeight;transform();
   };
   frame.onpointerup=frame.onpointercancel=()=>{start=null};
 }
}
function transform(){
 const edge=(scale-1)/2, bound=x=>Math.max(-edge,Math.min(edge,x));
 dx=bound(dx);dy=bound(dy);
 document.querySelectorAll('#large .plate').forEach(frame=>{
   const content=frame.querySelector('img');
   if(content){
     const area=frame.firstElementChild;
     area.style.transform='translate('+dx*frame.clientWidth+'px,'+dy*frame.clientHeight+'px) scale('+scale+')';
     frame.classList.toggle('drag',scale>1);
   }
 });
 $('#zoom').textContent=Math.round(scale*100)+'%';
 $('#minus').disabled=scale===1;$('#plus').disabled=scale===4;
}
function zoom(next){scale=Math.min(4,Math.max(1,next));transform()}
function openModal(selection){
 mode=selection;
 if(!modal.open)modal.showModal();
 $('#largeTitle').textContent=name(actor)+'　'+shot.title+'　'+roles[shot.role];
 $('#large').replaceChildren();$('#modes').replaceChildren();
 $('#large').className=mode<0?'grid':'grid solo';
 ['三图并排','AI 参考','拟合前','拟合后'].forEach((s,i)=>{
   tab($('#modes'),s,mode===i-1,()=>openModal(i-1));
 });
 (mode<0?[0,1,2]:[mode]).forEach(i=>makePlate($('#large'),i,true,shot,actor));
 dx=dy=0;zoom(1);
}
function select(a,v){
 actor=a;shot=v||actor.views.find(s=>s.id===shot.id)||actor.views[0];render();
 history.replaceState(null,"","#"+actor.id+"-"+shot.id);
}
function render(){
 const nav=$('#people'),angles=$('#angles');
 nav.replaceChildren();angles.replaceChildren();
 for(const a of actors){
   const b=tab(nav,'',actor===a,()=>select(a));
   add(b,'b',a.id.toUpperCase());b.append(a.label);
 }
 for(const [region,label] of [['head','头面'],['body','体型']]){
   const set=actor.views.filter(s=>s.region===region);
   if(!set.length)continue;
   const row=add(angles,'div','','tabs');add(row,'span',label);
   for(const s of set){
     const b=tab(row,s.title,shot===s,()=>select(actor,s));b.title=roles[s.role];
     if(s.role==='holdout')b.append(' ◇');
   }
 }
 const other=actor.views.filter(s=>s.region==='other');
 if(other.length){
   const menu=add(angles,'select');menu.id='more';menu.setAttribute('aria-label','其他镜头');
   const tip=add(menu,'option','动作与其他镜头');tip.disabled=true;
   for(const v of other){const opt=add(menu,'option',v.title);opt.value=v.id;
     if(v===shot){opt.selected=true;menu.className='selected'}
   }
   if(shot.region!=='other')menu.selectedIndex=0;
   menu.onchange=()=>select(actor,other.find(s=>s.id===menu.value));
 }
 $('#who').textContent=name(actor)+'　/　'+shot.title;
 $('#role').className='pill '+shot.role;$('#role').textContent=roles[shot.role];
 $('#count').textContent=shot.role==='review'?'':shot.n+' 个有效观测';
 delta($('#change'),shot.before,shot.after);$('#change').hidden=shot.role==='review';
 $('#note').textContent=shot.note||'';
 $('#units').textContent=shot.role==='review'?'此视角仅供目视检查，未计分。':
   shot.region==='head'?(shot.id==='profile'?'按头顶至下颏的投影高度归一化。':'按两侧面颊间的投影宽度归一化。'):'可见轮廓的宽度按全身投影高度归一化。';
 $('#register').hidden=!shot.anchors.length;
 const method=shot.region==='body'?'按全身高度等比显示，头顶对齐。':shot.id==='profile'?'按头高等比显示，头顶与鼻尖横坐标对齐。':'按投影面宽等比显示，双眼中点对齐。';
 $('#explain').textContent=($('#align').checked&&shot.anchors.length?method:'保留原构图。')+'点击放大，左右键切换。';
 $('#compare').replaceChildren();[0,1,2].forEach(i=>makePlate($('#compare'),i,false,shot,actor));
 overview();
 const table=$('#features tbody');table.replaceChildren();
 const diff=v=>v.after-v.reference;
 const cells=Object.entries(shot.measurements).sort((a,b)=>Math.abs(diff(b[1]))-Math.abs(diff(a[1])));
 for(const [label,v] of cells){
   const row=add(table,'tr');add(row,'td',label);
   for(const k of ['reference','before','after'])add(row,'td',metric(100*v[k]));
   add(row,'td',(diff(v)>0?'+':'')+(100*diff(v)).toFixed(3));
 }
 $('#features').hidden=!cells.length;
 $('#missing').textContent=shot.missing.length?'未参与计算的项目有'+shot.missing.join('、')+'。':'';
 $('#controls').hidden=!Object.keys(actor.parameters).length;
 $('#params').textContent=JSON.stringify(actor.parameters,null,2);
 if(modal.open)openModal(mode);
}
function overview(){
 const board=$('#sheet');
 $('#jump').hidden=$('#overview').hidden=shot.role==='review';
 if(shot.role==='review')return;
 const layout=shot.id+'-'+$('#align').checked;
 if(board.dataset.layout===layout)return;
 board.dataset.layout=layout;
 board.replaceChildren();
 $('#sheetTitle').textContent='八人对照　/　'+shot.title+'　·　'+roles[shot.role];
 for(const a of actors){
   const view=a.views.find(v=>v.id===shot.id);
   if(!view)continue;
   const card=add(board,'article'),title=add(card,'div','','row');
   add(title,'button',name(a)+' ↗').onclick=()=>{select(a,view);$('#top').scrollIntoView()};
   delta(add(title,'small'),view.before,view.after);
   const grid=add(card,'div','','grid');
   [0,1,2].forEach(i=>makePlate(grid,i,false,view,a));
 }
}
function summary(){
 const jump=(a,v)=>{select(a,v);$('#top').scrollIntoView()};
 for(const a of actors){
   const row=add($('#summary tbody'),'tr');
   const b=add(add(row,'td'),'button',name(a));b.onclick=()=>jump(a);
   for(const area of ['head','body'])for(const role of ['fit','holdout']){
     const cell=add(row,'td'), subset=a.views.filter(v=>v.region===area&&v.role===role&&v.n>0);
     if(!subset.length){cell.textContent='未测';continue}
     const mean=k=>subset.reduce((sum,v)=>sum+v[k],0)/subset.length;
     const x=mean('before'),y=mean('after');
     const link=add(cell,'button',metric(x)+' → '+metric(y));
     link.onclick=()=>jump(a,subset[0]);link.title=subset.map(v=>v.title).join('、');
     delta(add(link,'small'),x,y);
   }
 }
 if(Object.keys(aggregate).length){
   const row=add($('#summary tbody'),'tr');
   add(add(row,'td'),'strong','八人平均');
   for(const k of ['head_fit','head_holdout','body_fit','body_holdout']){
     const v=aggregate[k],cell=add(row,'td');
     add(cell,'strong',metric(v.before)+' → '+metric(v.after));
     delta(add(cell,'small'),v.before,v.after);
   }
 }
}
function step(n){
 const views=actor.views;
 select(actor,views[(views.indexOf(shot)+n+views.length)%views.length]);
}
$('#align').onchange=render;
$('#prev').onclick=$('#left').onclick=()=>step(-1);
$('#next').onclick=$('#right').onclick=()=>step(1);
$('#expand').onclick=()=>openModal(-1);$('#close').onclick=()=>modal.close();
$('#minus').onclick=()=>zoom(scale-.5);$('#plus').onclick=()=>zoom(scale+.5);$('#zoom').onclick=()=>zoom(1);
$('#large').onwheel=e=>{e.preventDefault();zoom(scale+(e.deltaY<0?.25:-.25))};
modal.onclose=()=>$('#large').replaceChildren();
modal.onclick=e=>{if(e.target===modal)modal.close()};
document.onkeydown=e=>{
 if(e.altKey||e.ctrlKey||e.metaKey||e.target.tagName==='SELECT')return;
 if(e.key==='ArrowLeft'||e.key==='ArrowRight'){e.preventDefault();step(e.key==='ArrowRight'?1:-1)}
};
$('#credits').hidden=!credits;
function route(){
 const [key,id]=location.hash.slice(1).split('-');
 const a=actors.find(x=>x.id===key),v=a?.views.find(x=>x.id===id);
 if(v){actor=a;shot=v;window.scrollTo(0,0)}
 else if($('#compare img'))return;
 render();
}
window.addEventListener('hashchange',route);
route();summary();
</script></body></html>
"""


def main():
    parser = argparse.ArgumentParser(description=__doc__)
    parser.add_argument("root", type=Path)
    root = parser.parse_args().root.resolve()
    data = json.dumps(manifest(root), ensure_ascii=True, allow_nan=False).replace("<", "\\u003c")
    target = root / "index.html"
    target.write_text(HTML.replace("__DATA__", data), encoding="utf-8")
    print(target)


if __name__ == "__main__":
    main()

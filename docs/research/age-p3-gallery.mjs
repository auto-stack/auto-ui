// Generate an offline comparison page next to the release CLI captures.
import fs from 'node:fs';
import {join} from 'node:path';
const dir=process.argv[2];
const summary=JSON.parse(fs.readFileSync(join(dir,'summary.json'),'utf8'));
if (!summary.passed) throw Error('acceptance must pass first');
const comparisons=[
    ['面部表情','自然表情','张口','lab/portrait','lab/speech','观察下颌、唇缘、牙齿与眼睑的联动。'],
    ['闭眼','睁眼','闭眼','lab/portrait','lab/blink','沿眼睑移动分隔线，检查睫毛是否仍贴合眼缘。'],
    ['角膜反光','左侧主光','右侧主光','lab/eyes','relight/eyes','两次渲染使用相同的姿势与机位。观察角膜上的亮点如何随光源移动。'],
    ['光照对照','光学参数归零','开启光学效果','matte/portrait','lab/portrait','对照皮肤扩散、薄处透光、角膜和唇部湿润高光。基础 PBR 始终启用。'],
    ['口腔回读','程序化实例','GLB 回读','lab/mouth','reloaded/mouth','对齐唇线、上下牙齿和舌面。两边应接近重合。'],
    ['肘部修正','线性蒙皮','开启修正','wave_linear/elbow','wave/elbow','同一挥手姿势。沿肘窝和袖口移动分隔线，检查弯曲时的轮廓。'],
    ['膝部修正','线性蒙皮','开启修正','squat_linear/knee','squat/knee','同一深蹲姿势。比较膝部与裤腿外侧轮廓。'],
    ['侧面回读','程序化实例','GLB 回读','lab/profile','reloaded/profile','从侧面检查发际线、耳部和眉毛。'],
    ['多人同屏','起始姿势','动作中段','crew/start','crew/action','三个角色使用不同的体型、肤色和发型种子，每人保留全部 16 个形变目标。']
];
for(const [,,,a,b] of comparisons) for(const key of [a,b])fs.accessSync(join(dir,key+'.png'));
const data=JSON.stringify({summary,comparisons}).replaceAll('<','\\u003c');
const html=`<!doctype html>
<html lang="zh-CN"><meta charset="utf-8"><meta name="viewport" content="width=device-width,initial-scale=1">
<title>AGE · P3 人物实机对照</title>
<style>
*{box-sizing:border-box}body{margin:0;background:#101717;color:#f0f4ee;font:15px/1.65 system-ui,"Microsoft YaHei",sans-serif}
main{max-width:1330px;margin:auto;padding:26px clamp(16px,4vw,58px)}
header,footer,.labels{display:flex;justify-content:space-between;align-items:center;gap:12px;flex-wrap:wrap}
header{border-bottom:1px solid #334544;padding-bottom:16px;color:#9db3ae}b{color:#8ce0bb;letter-spacing:.1em}
.grid{display:grid;grid-template-columns:250px 1fr;gap:30px;margin-top:24px}h1{font-size:26px;margin:0 0 12px}
nav{display:flex;gap:4px;flex-direction:column}button{font:inherit;color:#c0cdca;background:none;border:0;text-align:left;padding:9px 13px;cursor:pointer;border-radius:6px}
button:hover{background:#1e3130}button[aria-pressed=true]{color:#17221e;background:#9ae2c5;font-weight:bold}
section{min-width:0}.pic{position:relative;isolation:isolate;overflow:hidden;border-radius:10px;background:#0d1212}
img{display:block;width:100%}#right{position:absolute;inset:0;clip-path:inset(0 0 0 var(--split,50%))}
.line{position:absolute;top:0;bottom:0;left:var(--split,50%);width:2px;background:white;box-shadow:0 0 5px #0007}
input{width:100%;accent-color:#9ae2c5;margin:10px 0 0;cursor:ew-resize}.labels{margin-bottom:8px;color:#bcd4cd}
p{color:#a8bdb7;margin:8px 0 14px}.facts{font-variant-numeric:tabular-nums;border-top:1px solid #334544;margin-top:18px;padding-top:15px}
footer{padding-top:16px;border-top:1px solid #334544}a{color:#95d3bd}a:hover{color:#fff}
@media(max-width:790px){.grid{display:block}nav{flex-direction:row;overflow-x:auto;white-space:nowrap}.facts{border:0;margin:0;padding:0}}
</style>
<main><header><b>AGE　/　P3　人物实机对照</b><span id="device"></span></header>
<div class="grid"><aside><h1>角色细节检查</h1><nav></nav><p class="facts" id="facts"></p></aside>
<section><div class="labels"><span id="a"></span><span id="b"></span></div>
<div class="pic"><img id="left" alt=""><img id="right" alt=""><div class="line"></div></div>
<input type="range" min="0" max="100" value="50" aria-label="拖动对照分隔线"><p id="note"></p></section></div>
<footer><span>拖动滑块，或按左右方向键比较两次实机渲染。</span><a href="faces/index.html">12 种独立表情</a><a href="lab/report.html">人物与 LOD</a><a href="crew/report.html">多人动作</a><a href="summary.json">验收数据</a></footer></main>
<script>
const {summary:s,comparisons:c}=${data};
const el=id=>document.getElementById(id), bar=document.querySelector('input');
el('device').textContent=s.adapter+'   /   '+s.backend+'   /   '+s.totalFrames+' 帧';
el('facts').textContent='配方 '+s.packedBytes.toLocaleString()+' B · '+s.channels.length+' 个形变通道 · '+s.clips.length+' 段动作';
const controls=c.map(([title],i)=>{const b=document.createElement('button');b.textContent=String(i+1).padStart(2,'0')+'　'+title;b.onclick=()=>choose(i);document.querySelector('nav').append(b);return b});
function choose(i){
 const [title,a,b,x,y,note]=c[i];controls.forEach((v,j)=>v.setAttribute('aria-pressed',i===j));
 el('a').textContent=a;el('b').textContent=b;el('note').textContent=note;el('left').alt=title+' '+a;el('right').alt=title+' '+b;
 el('left').src=x+'.png';el('right').src=y+'.png';bar.value=50;bar.oninput();
}
bar.oninput=()=>document.querySelector('.pic').style.setProperty('--split',bar.value+'%');
choose(0);
</script></html>`;
fs.writeFileSync(join(dir,'index.html'),html,{flag:'wx'});

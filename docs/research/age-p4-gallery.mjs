// Generate an offline comparison page next to the release CLI captures.
import fs from 'node:fs';
import {join} from 'node:path';
const dir=process.argv[2];
const summary=JSON.parse(fs.readFileSync(join(dir,'summary.json'),'utf8'));
if (!summary.passed) throw Error('acceptance must pass first');
const comparisons=[
    ['同一拓扑，三种体型','待机','行走、挥手、深蹲','sizes/range','crew/motion','三人共用同一张 HM08 四边形网格。身高、肩宽、骨盆、体脂和肌肉参数独立调整。'],
    ['原生头部细分','控制网格','细分一次','native/portrait','smooth/portrait','比较鼻翼、唇线和下颌轮廓。两张图保留 HM08 的头部。'],
    ['全身细分','控制网格','细分一次','native/near','smooth/near','比较肩膀、手指和膝盖的轮廓。'],
    ['侧面轮廓','控制网格','细分一次','native/side','smooth/side','沿侧面检查眉弓、耳廓、发际线与颈部。'],
    ['动态表情','自然表情','开口元音','lab/portrait','lab/vowel','切换到适配的表演头部，检查下颌、牙齿与唇角。'],
    ['对白驱动','静音区间','有声区间','speech/quiet','speech/talk','从同一段 WAV 的前 32 个关键点选取静音与有声时刻。'],
    ['口型回读','直接生成','重新加载 GLB','direct/vowel','glb/vowel','用相同镜头比较静态烘焙材质、骨骼与形变曲线。两边均关闭动态解算。'],
    ['披风受力','无风','有风','calm/cloth','wind/cloth','骨架和机位固定，比较下摆与褶皱。'],
    ['发片受力','无风','有风','calm/hair','wind/hair','比较相同姿势下的发梢和发根。'],
    ['往返 LOD','靠近','远离后返回','lab/near','lab/return','两个画面应逐像素一致。']
];
if(!summary.dialogue)comparisons.splice(5,1);
for(const [,,,a,b] of comparisons) for(const key of [a,b])fs.accessSync(join(dir,key+'.png'));
const data=JSON.stringify({summary,comparisons}).replaceAll('<','\\u003c');
const links=[['details/index.html','4K 与情绪'],['retopo/check/report.html','重拓扑动作']].filter(([path])=>fs.existsSync(join(dir,path))).map(([path,label])=>'<a href="'+path+'">'+label+'</a>').join('');
const html=`<!doctype html>
<html lang="zh-CN"><meta charset="utf-8"><meta name="viewport" content="width=device-width,initial-scale=1">
<title>AGE · P4 人物实机对照</title>
<style>
*{box-sizing:border-box}body{margin:0;background:#101717;color:#f0f4ee;font:15px/1.65 system-ui,"Microsoft YaHei",sans-serif}
main{max-width:1330px;margin:auto;padding:26px clamp(16px,4vw,58px)}
header,footer,.labels{display:flex;justify-content:space-between;align-items:center;gap:12px;flex-wrap:wrap}
header{border-bottom:1px solid #334544;padding-bottom:16px;color:#9db3ae}b{color:#8ce0bb;letter-spacing:.1em}
.grid{display:grid;grid-template-columns:260px 1fr;gap:30px;margin-top:24px}h1{font-size:26px;margin:0 0 12px}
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
<main><header><b>AGE　/　P4　人物实机对照</b><span id="device"></span></header>
<div class="grid"><aside><h1>人体与动态检查</h1><nav></nav><p class="facts" id="facts"></p></aside>
<section><div class="labels"><span id="a"></span><span id="b"></span></div>
<div class="pic"><img id="left" alt=""><img id="right" alt=""><div class="line"></div></div>
<input type="range" min="0" max="100" value="50" aria-label="拖动对照分隔线"><p id="note"></p></section></div>
<footer><span>拖动滑块或按左右方向键比较实机渲染。</span>${links}<a href="subdivision/report.json">网格报告</a><a href="lab/report.html">人物与 LOD</a><a href="crew/report.html">多人动作</a><a href="summary.json">验收数据</a></footer></main>
<script>
const {summary:s,comparisons:c}=${data};
const el=id=>document.getElementById(id), bar=document.querySelector('input');
el('device').textContent=s.adapter+'   /   '+s.backend+'   /   '+s.totalFrames+' 帧';
el('facts').textContent='配方 '+s.packedBytes.toLocaleString()+' B · '+s.channels.length+' 个形变通道 · '+s.clips.length+' 段动作 · '+s.high.faces.toLocaleString()+' 个细分四边面';
const controls=c.map(([title],i)=>{const b=document.createElement('button');b.textContent=String(i+1).padStart(2,'0')+'　'+title;b.onclick=()=>choose(i);document.querySelector('nav').append(b);return b});
function choose(i){
 const [title,a,b,x,y,note]=c[i];controls.forEach((v,j)=>v.setAttribute('aria-pressed',i===j));
 el('a').textContent=a;el('b').textContent=b;el('note').textContent=note;el('left').alt=title+' '+a;el('right').alt=title+' '+b;
 el('left').src=x+'.png';el('right').src=y+'.png';bar.value=i===0?0:50;bar.oninput();
}
bar.oninput=()=>document.querySelector('.pic').style.setProperty('--split',bar.value+'%');
choose(0);
</script></html>`;
fs.writeFileSync(join(dir,'index.html'),html,{flag:'wx'});

// Standalone offline gallery for age-identity-check.mjs. No CDN or fetch.
import fs from 'node:fs';
import {join} from 'node:path';
const dir=process.argv[2], at=n=>join(dir,n);
const s=JSON.parse(fs.readFileSync(at('summary.json'),'utf8'));
if(!s.passed)throw Error('run age-identity-check first');
const names=['修长','运动','厚实','曲线','宽肩'];
const buttons=[['team/motion','动作'],['vest/lineup','背心'],['jacket/lineup','夹克']];
const pairs=[
 ['双侧眨眼','direct/rest','direct/blink','使用原生眼睑和睫毛。两帧来自待机动画的不同时刻。'],
 ['单眼控制','wink/rest','winkRight/rest','两帧都固定头部。左右方向以角色自身为准。'],
 ['下颌与舌面','still/rest','speech/rest','保持骨架、相机和灯光固定，比较原生唇环、牙弓与口腔。'],
 ['两种口型','direct/vowel','direct/round','内嵌口型时间轴分别采样开口和圆唇元音。'],
 ['情绪','smile/rest','surprise/rest','比较微笑与惊讶。两帧仅改变动作参数。'],
 ['身份展开','direct/rest','resolved/rest','左为种子，右为展开后的可编辑 Atom。同一镜头应完全重合。'],
 ['GLB 回读','direct/vowel','imported/vowel','同一角色的程序化实例与 GLB 回读，包含夹克、五段动作和 28 个形变通道。']
];
const paths=[...buttons.map(v=>v[0]),...pairs.flatMap(v=>v.slice(1,3)),...s.actors.map(v=>v.name+'-face/rest')];
for(const p of paths)fs.accessSync(at(p+'.png'));
const details=s.actors.map((p,i)=>'<article><a href="'+p.name+'-face/rest.png"><img src="'+p.name+'-face/rest.png" alt="'+names[i]+'"></a><div class="meta"><strong>'+names[i]+'</strong><span>SEED '+p.seed+'</span></div><small>控制面高 '+p.height.toFixed(3)+' m</small><br><small>最小间隙 '+p.vest.min_gap_mm.toFixed(2)+' / '+p.jacket.min_gap_mm.toFixed(2)+' mm</small><div class="files"><a href="'+p.filename+'">背心</a><a href="'+p.alternate+'">夹克</a><a href="'+p.name+'-cage/report.json">网格</a></div></article>').join('');
const controls=(data,idx)=>data.map((c,i)=>'<button aria-pressed="'+(i===0)+'">'+c[idx]+'</button>').join('');
const html=`<!doctype html>
<html lang="zh-CN"><head><meta charset="utf-8"><meta name="viewport" content="width=device-width,initial-scale=1">
<title>AGE 3D · 原生角色实机检查</title>
<style>
*{box-sizing:border-box}body{margin:0;background:#101619;color:#f1f3f4;font:15px/1.6 system-ui,"Microsoft YaHei",sans-serif}main{max-width:1440px;margin:auto;padding:25px clamp(16px,4vw,58px)}
header,.row,.meta,footer,.files,nav{display:flex;justify-content:space-between;align-items:center;gap:12px;flex-wrap:wrap}
header,footer{color:#9aaeb6;font-size:13px;border-bottom:1px solid #314148;padding-bottom:17px}header b{color:#ffc577;letter-spacing:.15em}
section{margin-block:34px}h1,h2,p{margin:0}h1{font-size:clamp(24px,3vw,38px);font-weight:650}h2{font-size:24px}p{color:#9db4bd;margin:8px 0 17px}
nav{gap:5px;justify-content:flex-start}button{border:1px solid #3c5158;border-radius:5px;cursor:pointer;color:#cfdee5;background:#182126;padding:8px 17px;font:inherit}button:hover{border-color:#ffd79b}button[aria-pressed=true]{background:#ffc577;color:#192328;border-color:#ffc577}
img{width:100%;display:block;border-radius:8px}a{color:#9bdbdc;text-decoration:none}a:hover{text-decoration:underline}
.cards{display:grid;grid-template-columns:repeat(5,1fr);gap:12px}article{border-radius:10px;background:#1b252a;border:1px solid #314148;padding:9px;min-width:0}article img{border-radius:5px}small,.meta span{font-size:12px;color:#b4c6ce;font-variant-numeric:tabular-nums}.meta{margin:10px 0 6px;padding:0}.meta span{color:#ffc577}.files{font-size:13px;border-top:1px solid #354850;margin-top:10px;padding-top:9px}
.lab{display:grid;grid-template-columns:minmax(188px,1fr) minmax(0,3.1fr);gap:26px;align-items:start}aside nav{flex-direction:column;align-items:stretch}aside button{text-align:left}.pic{position:relative;overflow:hidden}#b{position:absolute;inset:0;clip-path:inset(0 0 0 var(--pos,50%))}.line{position:absolute;left:var(--pos,50%);height:100%;top:0;background:#fff;width:2px;box-shadow:0 0 5px #0007}input{width:100%;accent-color:#ffc577;margin:14px 0}.metrics{font-variant-numeric:tabular-nums;color:#adbec6;border-top:1px solid #34444b;padding-top:16px;margin-top:20px;font-size:13px}
footer{border-top:1px solid #34444b;border-bottom:0;justify-content:flex-start;padding:18px 0}
@media(max-width:930px){.cards{grid-template-columns:repeat(3,1fr)}}@media(max-width:720px){.lab{display:block}aside nav{flex-direction:row;margin-bottom:16px}button{font-size:13px;padding:6px 10px}.cards{grid-template-columns:1fr 1fr}.meta{gap:5px}}
</style></head><body>
<main><header><b>AGE　/　3D　　HM08</b><span>${s.adapter}　·　${s.backend}　·　${s.frames} 帧　·　每边 2 倍采样</span></header>
<section><div class="row"><h1>五种体型，两套外衣</h1><nav id="group">${controls(buttons,1)}</nav></div>
<p>每名角色使用独立身份种子。切换到背心或夹克，检查同一待机姿势下的肩部、腰线和袖口。</p>
<img id="stage" src="team/motion.png" alt="五人动作实机截图"></section>
<section><h2>检查各角色的脸型与服装</h2><p>点击头像查看原图。间隙按背心、夹克的顺序列出，沿静止姿态的对应体表法线测量。它不能排除动画中的穿插。</p>
<div class="cards">${details}</div></section>
<section class="lab"><aside><h2>原生面部表演</h2><p>左右拖动滑块对照两次实机渲染。</p><nav id="pairs">${controls(pairs,0)}</nav>
<div class="metrics">单人配方 ${s.packedBytes.toLocaleString()} B<br>GLB ${(s.glbBytes/1048576).toFixed(2)} MiB<br>GLB 回读最大平均误差 ${(Math.max(...s.glbMae)*100).toFixed(4)}%</div></aside>
<div><div class="pic"><img id="a" src="direct/rest.png" alt="对照左侧"><img id="b" src="direct/blink.png" alt="对照右侧"><div class="line"></div></div>
<input aria-label="分隔线位置" type="range" min="0" max="100" value="50"><p id="note"></p></div></section>
<footer><a href="human_identity.age3d.at">种子配方</a><a href="editable.age3d.at">展开配方</a><a href="hero/base.obj">四边面 OBJ</a><a href="guide.glb">动画 GLB</a><a href="direct/report.html">全身和侧面</a><a href="team/report.html">五人场景</a><a href="summary.json">验证数据</a></footer></main>
<script>
const q=s=>document.querySelector(s);
function wire(id,data,apply){
  const items=Array.from(q(id).children);
  items.forEach((item,i)=>item.onclick=()=>{
    items.forEach((b,j)=>b.setAttribute('aria-pressed',j===i));apply(data[i]);
  });
  items[0].onclick();
}
const bar=q('input');bar.oninput=()=>q('.pic').style.setProperty('--pos',bar.value+'%');
wire('#group',${JSON.stringify(buttons)},([image,title])=>{q('#stage').src=image+'.png';q('#stage').alt=title});
wire('#pairs',${JSON.stringify(pairs)},([name,a,b,note])=>{q('#a').src=a+'.png';q('#b').src=b+'.png';q('#note').textContent=note;bar.value=50;bar.oninput()});
</script></body></html>`;
fs.writeFileSync(at('index.html'),html,{flag:'wx'});

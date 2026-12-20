// After age-p3-check.mjs, render one isolated channel at a time on a fixed rig.
import fs from 'node:fs';
import assert from 'node:assert/strict';
import {resolve,join} from 'node:path';
import {execFileSync} from 'node:child_process';
const base=resolve(process.argv[2]);
const dir=join(base,'faces');
const cli=join(base,process.platform==='win32'?'age-asset.exe':'age-asset');
const run=(...args)=>JSON.parse(execFileSync(cli,args,{cwd:dir,encoding:'utf8'}));
const scene=JSON.parse(fs.readFileSync(join(base,'actor.json')));
const p=scene.meshes.arden;
delete p.expressions;
delete p.lod;
scene.width=880;
scene.height=880;
scene.shots=[{name:'still',eye:[0,1.675,0.504],target:[0,1.672,0.012],fov:38,time:0}];
const names=['neutral','blink','smile','brow','jaw_open','pucker','frown','squint','sneer','cheek_puff','blink_left','blink_right','brow_down'];
const labels=['静止','闭眼','微笑','抬眉','张口','噘嘴','嘴角下压','眯眼','提上唇','鼓腮','左眼闭合','右眼闭合','压眉'];
const results={};
const images=new Set();
fs.mkdirSync(dir);
for(const [i,name] of names.entries()){
    p.performance={rest:i>3?{[name]:1}:{}};
    // Use the automatic clock at a peak for each of the original three channels.
    delete p.expressions;
    if(i>0 && i<=3){
        p.expressions={blink_period:4,period:4,phase:0,smile:0,brow:0};
        if(i===1)p.expressions.phase=0.5;
        if(i===2)Object.assign(p.expressions,{blink_period:8,period:4,smile:1});
        if(i===3)Object.assign(p.expressions,{phase:0.25,brow:1});
    }
    // Keep skeletal motion fixed for the smile peak as well.
    if(i===2)Object.assign(p.expressions,{phase:0.46,blink_duration:0.06});
    fs.writeFileSync(join(dir,name+'.json'),JSON.stringify(scene),{flag:'wx'});
    const report=run('check',name+'.json',name,...(i?['--baseline','neutral']:[]));
    assert(report.passed);
    const mae=report.shots[0].inspection.baseline_mae;
    assert(i===0||mae>0,name);
    images.add(fs.readFileSync(join(dir,name,'still.png')).toString('base64'));
    results[name]=mae;
}
assert.equal(images.size,names.length);
fs.writeFileSync(join(dir,'results.json'),JSON.stringify(results,null,2));
const cards=names.map((n,i)=>`<a href="${n}/still.png"><img src="${n}/still.png" alt="${labels[i]}"><strong>${labels[i]}</strong><code>${n}</code></a>`).join('');
fs.writeFileSync(join(dir,'index.html'),`<!doctype html><html lang="zh-CN"><meta charset="utf-8"><meta name="viewport" content="width=device-width,initial-scale=1"><title>AGE · 独立表情</title><style>
body{background:#101717;color:#f4f5ed;font:16px/1.5 system-ui,sans-serif;max-width:1350px;margin:auto;padding:3vw}main{display:grid;grid-template-columns:repeat(auto-fit,minmax(min(100%,270px),1fr));gap:16px}img{width:100%;display:block;margin-bottom:8px;border-radius:8px}a{color:#9ae2c5;text-decoration:none}code{margin-left:10px;color:#a8bdb7}main a{padding:12px;background:#1b2828;border-radius:12px}</style>
<a href="../index.html">← 返回实机对照</a><h1>面部表情 · 独立通道</h1><p>固定机位、骨骼时刻和灯光，每次只驱动一个表情。点击图片查看原始 PNG。</p><main>${cards}</main></html>`);
console.log(JSON.stringify(results));

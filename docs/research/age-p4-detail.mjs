// Additional inspection in a completed age-p4-check.mjs output folder.
import assert from 'node:assert/strict';
import {execFileSync} from 'node:child_process';
import {join, resolve} from 'node:path';
import fs from 'node:fs';
const [root,exe='age-asset.exe']=process.argv.slice(2);
const base=resolve(root), dir=join(base,'details');
fs.mkdirSync(dir);
const age=(...args)=>JSON.parse(execFileSync(join(base,exe),args,{cwd:dir,encoding:'utf8',maxBuffer:8<<20}));
const save=(name,data)=>fs.writeFileSync(join(dir,name),JSON.stringify(data,null,2),{flag:'wx'});
const load=name=>JSON.parse(fs.readFileSync(join(base,name),'utf8'));
assert(load('summary.json').passed);
const sizes=[];
age('skin-bake','../smooth.age3d.at','river','4096','pbr');
for (const name of fs.readdirSync(join(dir,'pbr')).filter(n=>n.endsWith('.png'))){
    const b=fs.readFileSync(join(dir,'pbr',name));
    assert.equal(b.readUInt32BE(16),4096);
    assert.equal(b.readUInt32BE(20),4096);
    sizes.push([name,b.length]);
}
assert(sizes.length>=3);
const shots=[];
function capture(name,v,ref){
    save(name+'.json',v);
    age('convert',name+'.json',name+'.age3d.at');
    const r=age('check',name+'.age3d.at',name,'--ssaa','2',...(ref?['--baseline',ref]:[]));
    assert(r.passed);
    const diff=r.shots[0].inspection.baseline_mae;
    if(ref) assert(diff>0.00001,name+' had no visible effect');
    shots.push({name,diff});
}
const native=load('smooth.json');
const s=native.shots.find(t=>t.name==='portrait');
native.shots=[s];
native.meshes.river.skin_detail.size=4096;
capture('native4k',native);
const v=load('baked.json'), m=v.meshes.river;
v.shots=[s];
delete m.expressions;
m.face.smile=0;
m.skin_detail.size=1024;
delete m.anatomy;
m.base_mesh.subdivide=false;
m.action={};
capture('neutral',v);
for (const name of ['joy','sadness','anger','surprise','fear','disgust']){
    m.action={emotion:{[name]:0.9}};
    capture(name,v,'neutral');
}
m.action={au:{au46_left:1,au2_right:0.85,au12_left:0.55}};
capture('wink',v,'neutral');
save('summary.json',{passed:true,sizes,shots});
const cards=shots.map(({name},i)=>'<a href="'+name+'/report.html"><img src="'+name+'/portrait.png" alt="'+name+'"><b>'+['原生脸 · 4K','中性','喜悦','悲伤','愤怒','惊讶','恐惧','厌恶','左眼闭合'][i]+'</b></a>').join('');
const html='<!DOCTYPE html><html lang="zh-CN"><meta charset="utf-8"><meta name="viewport" content="width=device-width,initial-scale=1"><title>AGE · 角色表演</title><style>body{background:#101717;color:#eee;font:16px system-ui;margin:4%}main{display:grid;gap:1rem;grid-template-columns:repeat(auto-fit,minmax(min(100%,330px),1fr))}img{width:100%;border-radius:8px}a{color:#9ae2c5;text-decoration:none}p{color:#c3d3cb}</style><h1>AGE · 面部实机检查</h1><p>首张保留原生头部。其余八张使用同一套表演头像、同一机位与灯光。点击图片打开实机报告。</p><main>'+cards+'</main></html>';
fs.writeFileSync(join(dir,'index.html'),html,{flag:'wx'});
console.log(JSON.stringify({sizes,shots}));

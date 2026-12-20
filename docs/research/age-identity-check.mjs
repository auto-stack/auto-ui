// Offline HM08 identity, native expressions and tailored clothing acceptance.
import assert from 'node:assert/strict';
import {execFileSync} from 'node:child_process';
import {createHash} from 'node:crypto';
import fs from 'node:fs';
import {basename,join,resolve} from 'node:path';
import {fileURLToPath} from 'node:url';

const [exe,out]=process.argv.slice(2);
if(!exe || !out)throw Error('expected age-asset executable and a new output directory');
const root=resolve(out), at=name=>join(root,name);
fs.mkdirSync(root);
const tags=['slender','athletic','stocky','curvy','broad'];
const script='human_identity.age3d.at';
fs.copyFileSync(exe,at(basename(exe)));
fs.copyFileSync(fileURLToPath(new URL('../../crates/autographics-prototype/examples/asset3d/'+script,import.meta.url)),at(script));
const read=name=>JSON.parse(fs.readFileSync(at(name),'utf8'));
const write=(name,v)=>fs.writeFileSync(at(name),JSON.stringify(v,null,2),{flag:'wx'});
const bytes=name=>fs.statSync(at(name)).size;
const hash=v=>createHash('sha256').update(v).digest('hex');
const age=(...args)=>{
  console.log(args.join(' '));
  return JSON.parse(execFileSync(at(basename(exe)),args,{cwd:root,encoding:'utf8',windowsHide:true,maxBuffer:32<<20}));
};
function atom(name,v) {
  write(name+'.json',v);
  age('convert',name+'.json',name+'.age3d.at');
  return name+'.age3d.at';
}
const captures={};
function check(source,name,baseline) {
  const r=age('check',source,name,'--ssaa','2',...(baseline?['--baseline',baseline]:[]));
  assert(r.passed);
  captures[name]=r.shots.length;
  return r;
}
const diffs=r=>r.shots.map(v=>v.inspection.baseline_mae);
function cage(src,name) {
  age('base-mesh',src,'guide',name);
  const r=read(name+'/report.json');
  assert.equal(r.runtime_head,'hm08');
  assert(r.native_face);
  assert.equal(Object.keys(r.landmarks).length,70);
  assert.equal(r.vertices-r.edges+r.quads,2);
  for(const k of ['boundary_edges','orientation_conflicts','non_manifold_edges','degenerate_quads'])assert.equal(r[k],0);
  const obj=fs.readFileSync(at(name+'/base.obj'),'utf8');
  const records=obj.split('\n');
  return {hash:hash(obj),topology:hash(records.filter(row=>row.startsWith('f ')||row.startsWith('vt ')).join('\n')),height:r.bounds[1][1]-r.bounds[0][1],quads:r.quads,landmarks:r.landmarks};
}
const fit=(src,name)=>{
  const stats=age('pack',src,name+'.json').stats;
  const g=stats.garment_fits.guide;
  assert(g.samples>500 && g.boundary_edges>0 && g.min_gap_mm>0 && g.mean_gap_mm>=g.min_gap_mm && g.mean_gap_mm<=g.max_gap_mm);
  assert.equal(stats.bones,70);
  return stats;
};
const main=fit(script,'packed');
const source=read('packed.json');
const direct=check(script,'direct');
const expanded='editable.age3d.at';
age('resolve-human',script,'guide',expanded);
const lookup=check(expanded,'resolved','direct');
assert(diffs(lookup).every(x=>x===0),'seeded and explicit parameters must match');
const packed=check('packed.json','compact','direct');
assert(diffs(packed).every(x=>x===0));
const hero=cage(script,'hero');
const same=cage(expanded,'editable');
assert.equal(hero.hash,same.hash);
assert.equal(hero.quads,53512);
const {width,height,environment,shots}=source;
age('export-figure',script,'guide','guide.static.glb');
age('rig','human','guide.static.glb','guide.glb');
const skin=age('validate','guide.glb');
assert(skin.passed);
const b=fs.readFileSync(at('guide.glb'));
const gltf=JSON.parse(b.subarray(20,20+b.readUInt32LE(12)));
const names=gltf.meshes[0].extras.targetNames;
assert.equal(names.length,28);
assert.equal(gltf.animations.length,5);
const imported=check(atom('imported',{version:1,width,height,environment,shots,entities:[{id:'model',asset:{source:'guide.glb'},clip:'idle'}]}),'imported','direct');
assert(diffs(imported).every(x=>x<0.008));

const designs=[
  [[0.16,0.32,0.39],[0.74,0.83,0.78],'sweep'],
  [[0.58,0.17,0.051],[0.97,0.68,0.22],'crop'],
  [[0.18,0.24,0.40],[0.32,0.68,0.84],'crop'],
  [[0.32,0.084,0.14],[0.96,0.65,0.42],'sweep'],
  [[0.064,0.24,0.19],[0.67,0.88,0.61],'crop']
];
const people=[],stand={version:1,meshes:{bar:{kind:'box'},pod:{kind:'cylinder',segments:64},rim:{kind:'tube',segments:64,inner:0.49}},
  materials:{wall:{color:[0.029,0.053,0.077]},inset:{color:[0.024,0.043,0.059]},deck:{color:[0.051,0.082,0.117]},lamp:{emission:[0.3,0.62,0.83]}},
  root:[],shots:[source.shots[0]]};
function bar(material,position,scale){stand.root.push({mesh:'bar',material,position,scale})}
bar('wall',[0,1.5,-1.34],[18,7,0.13]);
bar('inset',[0,-0.16,0],[20,0.1,16]);
bar('deck',[0,0.14,-1.14],[18,0.3,0.21]);
bar('lamp',[0,0.292,-1.123],[18,0.012,0.21]);
for(let i=0;i<tags.length;i++){
  const name=tags[i],x=(i-2)*1.28;
  const [color,trim,hair]=designs[i], accent='accent'+i;
  stand.materials[accent]={emission:trim};
  bar('inset',[x,1.13,-1.24],[1.21,1.63,0.08]);
  bar('deck',[x,1.06,-1.18],[1.17,1.52,0.09]);
  for(let k=0;k<=i;k++)bar(accent,[x+(k-i/2)*0.088,1.884,-1.186],[0.048,0.02,0.045]);
  for (const [mesh,material,y,h,d] of [['pod','deck',-0.055,0.11,1.14],['rim',accent,0.001,0.002,1.056]]){
    stand.root.push({mesh,material,position:[x,y,0],scale:[d,h,d]});
  }
  const person=structuredClone(source);
  const m=person.meshes.guide;
  m.base_mesh.subdivide=false;
  m.identity={seed:[201,388,314,1107,1286][i],body:0.81,face:1,pigment:1};
  m.shapes={[name]:1};
  delete m.features; delete m.action;
  m.groom.seed=75+29*i;
  m.groom.density=0.74;
  m.face.hair=hair;
  m.face.hair_color=[[0.055,0.027,0.015],[0.113,0.045,0.015],[0.013,0.009,0.006],[0.17,0.059,0.019],[0.035,0.022,0.017]][i];
  m.skin_detail.size=1024;
  m.wardrobe.top_color=color.map(v=>0.54*v);
  m.wardrobe.accent_color=trim;
  m.garment={style:'vest',color,trim};
  // Use the same idle key and match camera height to the actual rest body.
  const filename=atom(name,person),measure=cage(filename,name+'-cage');
  const vest=fit(filename,name+'-vest-params').garment_fits.guide;
  m.garment.style='jacket';
  const alternate=atom(name+'-jacket',person);
  const jacket=fit(alternate,name+'-jacket-params').garment_fits.guide;
  const other=cage(alternate,name+'-second');
  assert.equal(measure.hash,other.hash);
  assert.deepEqual(measure.landmarks,other.landmarks);
  const scale=measure.height/1.787;
  const portrait=structuredClone(person);
  portrait.shots=[structuredClone(source.shots[0])];
  const shot=portrait.shots[0];
  for (const k of ['target','eye'])shot[k]=shot[k].map(v=>v*scale);
  check(atom(name+'-portrait',portrait),name+'-face');
  people.push({name,seed:m.identity.seed,x,vest,jacket,filename,alternate,height:measure.height,topology:measure.topology,hash:measure.hash});
}
assert.equal(new Set(people.map(p=>p.topology)).size,1);
assert.equal(new Set(people.map(p=>p.hash)).size,tags.length);
const stage=atom('studio',stand);
const subjects=people.map(p=>p.name);
const camera={eye:[0,1.17,7.27],target:[0,1.02,0],fov:22.6,time:0.01,subjects};
for(const style of ['vest','jacket','team']){
  const actors=people.map((p,i)=>({id:p.name,asset:{source:(style==='jacket'||(style==='team'&&i%2))?p.alternate:p.filename},
    position:[p.x,0,0],clip:style==='team'?['walk','wave','squat','idle','grip'][i]:'idle'}));
  const shots=[{name:'lineup',...camera}];
  if(style==='team')shots.push({name:'motion',...camera,time:0.73,motion:true});
  const data={version:1,width:1920,height:850,environment:{...environment,shadow_radius:4.1,lights:[
    {position:[-2.6,2.55,1.38],color:[1,0.80,0.67],energy:4,distance:4.8},
    {position:[1,2.5,-0.85],color:[0.44,0.76,1],energy:8,distance:4.5},
    {position:[2.6,2.25,1.4],color:[0.7,0.86,1],energy:3.5,distance:4.5}
  ]},entities:[{id:'studio',asset:{source:stage}},...actors],shots};
  check(atom(style,data),style);
}
const pose=structuredClone(source);
pose.modules.guide.clip='';
pose.shots=[pose.shots[0]];
pose.meshes.guide.action={};
delete pose.meshes.guide.expressions;
check(atom('still',pose),'still');
const tests={
  wink:{au:{au46_left:1,au2_right:0.7}},
  winkRight:{au:{au46_right:1,au2_left:0.7}},
  smile:{emotion:{joy:0.85}},
  surprise:{emotion:{surprise:0.9}},
  speech:{au:{au26:0.97,au25:0.35}}
};
const fixed={};
for(const [name,value] of Object.entries(tests)){
  pose.meshes.guide.action=value;
  const r=check(atom(name,pose),name,'still');
  fixed[name]=diffs(r)[0];
  assert(fixed[name]>0.00001);
}
const summary={passed:true,adapter:direct.adapter,backend:direct.backend,ssaa:direct.ssaa,captures,frames:Object.values(captures).reduce((a,b)=>a+b,0),
  sourceBytes:bytes(script),packedBytes:bytes('packed.json'),engineBytes:bytes(basename(exe)),staticBytes:bytes('guide.static.glb'),glbBytes:bytes('guide.glb'),
  hero:main,controlHash:hero.hash,seedMae:diffs(lookup),packedMae:diffs(packed),glbMae:diffs(imported),fixed,channels:names,actors:people};
write('summary.json',summary);
console.log(JSON.stringify({frames:summary.frames,glbMae:summary.glbMae,fixed,actors:people.map(v=>[v.name,v.height,v.vest.min_gap_mm,v.jacket.min_gap_mm])}));

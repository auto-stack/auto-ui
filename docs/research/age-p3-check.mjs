// P3 acceptance through the same release CLI as the AGE host.
// node docs/research/age-p3-check.mjs <age-asset.exe> <new-output-dir>
import fs from 'node:fs';
import {basename,join,resolve} from 'node:path';
import {fileURLToPath} from 'node:url';
import {execFileSync} from 'node:child_process';
import assert from 'node:assert/strict';

const [bin,path]=process.argv.slice(2);
if (!path) throw Error('expected executable and new output directory');
const out=resolve(path);
fs.mkdirSync(out);
const name='human_p3.age3d.at';
const copy=p=>fs.copyFileSync(p,join(out,basename(p)),fs.constants.COPYFILE_EXCL);
copy(bin);
copy(fileURLToPath(new URL('../../crates/autographics-prototype/examples/asset3d/'+name,import.meta.url)));
const read=file=>JSON.parse(fs.readFileSync(join(out,file),'utf8'));
const write=(file,data)=>fs.writeFileSync(join(out,file),JSON.stringify(data,null,2),{flag:'wx'});
const bytes=file=>fs.statSync(join(out,file)).size;
function age(...args){
    console.log(args.join(' '));
    const text=execFileSync(join(out,basename(bin)),args,{cwd:out,encoding:'utf8',maxBuffer:8<<20});
    return JSON.parse(text);
}
const atom=(id,doc)=>{
    write(id+'.json',doc);
    age('convert',id+'.json',id+'.age3d.at');
    return id+'.age3d.at';
};
const frames=[];
function check(input,dir,ref){
    const r=age('check',input,dir,...(ref?['--baseline',ref]:[]));
    assert(r.passed);
    frames.push({dir,count:r.shots.length});
    return r;
}
const mae=r=>Object.fromEntries(r.shots.map(s=>[s.name,s.inspection.baseline_mae]));
const pack=age('pack',name,'actor.json');
const scene=read('actor.json');
const first=check(name,'lab');
const lod=Object.fromEntries(first.shots.slice(-4).map(s=>[s.name,s.lod.scene[0]]));
assert.deepEqual(Object.values(lod).map(s=>s.level),[0,1,2,0]);
assert(lod.near.triangles>lod.mid.triangles && lod.mid.triangles>lod.far.triangles);
const same=(a,b)=>fs.readFileSync(join(out,a)).equals(fs.readFileSync(join(out,b)));
assert(same('lab/near.png','lab/return.png'));
const replay=check('actor.json','packed','lab');
assert(Object.values(mae(replay)).every(v=>v===0));

// Isolate optical parameters without changing topology or pose.
const shaders=structuredClone(scene);
const actor=shaders.meshes.arden;
delete actor.lod;
shaders.shots=scene.shots.filter(s=>['portrait','eyes','mouth'].includes(s.name));
const off=structuredClone(shaders);
Object.assign(off.meshes.arden.complexion,{diffusion:0,transmission:0,cornea:0,moisture:0});
const optical=check(atom('matte',off),'matte','lab');
assert(Object.values(mae(optical)).every(v=>v>0));
const lights=structuredClone(shaders);
lights.environment.sun=[0.71,0.26,0.52];
lights.environment.lights[1].position=[0.32,1.89,0.73];
lights.shots=lights.shots.filter(s=>s.name==='eyes');
check(atom('relight',lights),'relight');
assert(!same('lab/eyes.png','relight/eyes.png'));

const {width,height,environment}=scene;
const back={version:1,width,height,environment,entities:[{id:'actor',asset:{source:'arden.glb'},clip:'idle'}],
    shots:scene.shots.filter(s=>['portrait','speech','eyes','mouth','profile'].includes(s.name))};
age('export-figure',name,'arden','rest.glb');
age('rig','human','rest.glb','arden.glb');
const actorStats=age('validate','arden.glb').stats;
const glb=fs.readFileSync(join(out,'arden.glb'));
const doc=JSON.parse(glb.subarray(20,20+glb.readUInt32LE(12)));
const channels=doc.meshes[0].extras.targetNames;
assert.equal(channels.length,16);
assert.equal(doc.meshes[0].primitives[0].targets.length,16);
assert(doc.animations.every(c=>c.channels.some(ch=>ch.target.path==='weights')));
const reloaded=check(atom('reimport',back),'reloaded','lab');

// Same body and motion, with and without joint volume compensation.
const jointBase=structuredClone(shaders);
const elbow={name:'elbow',eye:[0.76,1.57,0.96],target:[0.42,1.476,0.02],time:4/30,fov:35};
const knee={name:'knee',eye:[0.92,0.58,0.77],target:[0,0.51,0.19],time:1,fov:39};
const joints={};
const jointReplay={};
for(const [clip,shot] of [['wave',elbow],['squat',knee]]){
    const variant=structuredClone(jointBase);
    variant.shots=[shot];
    variant.modules.arden.clip=clip;
    check(atom(clip,variant),clip);
    const imported=structuredClone(back);
    imported.shots=[shot];
    imported.entities[0].clip=clip;
    jointReplay[clip]=mae(check(atom(clip+'_glb',imported),clip+'_glb',clip))[shot.name];
    variant.meshes.arden.anatomy.correctives=0;
    const compare=check(atom(clip+'_linear',variant),clip+'_linear',clip);
    const delta=mae(compare)[shot.name];
    assert(delta>0);
    joints[clip]=delta;
}
// Three different hair seeds, per-character controls and all 16 targets.
const crew=[];
for (const [i,clip] of ['walk','wave','squat'].entries()){
    const v=structuredClone(shaders);
    const p=v.meshes.arden;
    p.groom.seed+=i;
    p.groom.volume=[0.9,1.08,1.15][i];
    p.face.hair=['crop','sweep','sweep'][i];
    p.face.hair_color=[[0.042,0.016,0.01],[0.085,0.031,0.013],[0.21,0.094,0.039]][i];
    p.face.skin=[[0.31,0.134,0.07],[0.55,0.274,0.175],[0.68,0.39,0.29]][i];
    p.wardrobe.top_color=[[0.24,0.083,0.036],[0.025,0.19,0.19],[0.046,0.093,0.21]][i];
    p.anatomy.muscle=[0.24,0.83,0.56][i];
    p.anatomy.arms=[0.89,1.12,1.02][i];
    p.performance.phase=i*0.23;
    p.skin_detail.size=1024;
    v.shots=[scene.shots[0]];
    const source=atom('actor'+i,v);
    crew.push({id:'actor'+i,asset:{source},clip,position:[(i-1)*1.32,0,0],rotation:[0,14*(1-i),0]});
}
const shots=[0.16,0.78].map((time,i)=>({name:i?'action':'start',eye:[0.15,1.27,4.42],target:[0.04,0.958,0],fov:35,time,motion:!!i,subjects:crew.map(e=>e.id)}));
const stage={version:1,meshes:{wall:{kind:'box'},pad:{kind:'cylinder',segments:64},rim:{kind:'tube',inner:0.493,segments:64}},
    materials:{hull:{color:[0.019,0.045,0.059],roughness:0.78},floor:{color:[0.058,0.087,0.108],roughness:0.8},
        trim:{color:[0.045,0.14,0.16],emission:[0.08,0.54,0.56]},edge:{color:[0.25,0.17,0.08],emission:[0.6,0.29,0.06]}},
    root:[{mesh:'wall',material:'floor',position:[0,-0.116,0],scale:[18,0.08,12]},
        {mesh:'wall',material:'hull',position:[0,1.2,-1.78],scale:[18,9,0.1]},
        {mesh:'wall',material:'trim',position:[0,0.115,-1.71],scale:[16,0.008,0.04]}],
    shots:[scene.shots[0]]};
for (let i=-1;i<=1;i++){
    stage.root.push({mesh:'pad',material:'floor',position:[i*1.32,-0.038,0],scale:[1.21,0.076,1.21]},
        {mesh:'rim',material:i?'trim':'edge',position:[i*1.32,0.001,0],scale:[1.115,0.002,1.115]});
}
for(const x of [-2.82,-0.94,0.94,2.82]){
    stage.root.push({mesh:'wall',material:'floor',position:[x,1.36,-1.69],scale:[0.035,5,0.065]});
}
const entities=[{id:'stage',asset:{source:atom('stage',stage)}},...crew];
const crowd=check(atom('crew',{version:1,width:1440,height:900,environment:{...environment,shadow_radius:3.85},entities,shots}),'crew');
assert.equal(crowd.stats.skinned_draws,3);
const summary={passed:true,adapter:first.adapter,backend:first.backend,frames,totalFrames:frames.reduce((s,r)=>s+r.count,0),
    sourceBytes:bytes(name),packedBytes:pack.stats.packed_bytes,staticBytes:bytes('rest.glb'),animatedBytes:bytes('arden.glb'),
    geometry:pack.stats,channels,clips:actorStats.clips.model,lod,packedMae:mae(replay),glbMae:mae(reloaded),jointReplay, opticsMae:mae(optical),correctiveMae:joints,
    crowd:{vertices:crowd.stats.skin_vertices,sceneTriangles:crowd.stats.instanced_triangles}};
write('summary.json',summary);
console.log(JSON.stringify(summary));

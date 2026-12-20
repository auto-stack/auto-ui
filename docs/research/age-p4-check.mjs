// Local AGE P4 regression. Input WAV is spoken dialogue, never fetched here.
import fs from 'node:fs';
import {basename,join,resolve} from 'node:path';
import {fileURLToPath} from 'node:url';
import {execFileSync} from 'node:child_process';
import assert from 'node:assert/strict';
import {createHash} from 'node:crypto';
const [bin,path,speech]=process.argv.slice(2);
if(!path)throw Error('usage: node age-p4-check.mjs <age-asset> <new-dir> [speech.wav]');
const dir=resolve(path), file=n=>join(dir,n);
fs.mkdirSync(dir);
const copy=src=>fs.copyFileSync(src,file(basename(src)),fs.constants.COPYFILE_EXCL);
const actor='human_p4.age3d.at';
copy(bin);
copy(fileURLToPath(new URL('../../crates/autographics-prototype/examples/asset3d/'+actor,import.meta.url)));
const read=n=>JSON.parse(fs.readFileSync(file(n),'utf8'));
const write=(n,v)=>fs.writeFileSync(file(n),JSON.stringify(v,null,2),{flag:'wx'});
const size=n=>fs.statSync(file(n)).size;
const digest=n=>createHash('sha256').update(fs.readFileSync(file(n))).digest('hex');
function age(...args){
    console.log(args.join(' '));
    return JSON.parse(execFileSync(file(basename(bin)),args,{cwd:dir,encoding:'utf8',maxBuffer:8<<20}));
}
function atom(id,v){
    write(id+'.json',v);
    const dst=id+'.age3d.at';
    age('convert',id+'.json',dst);
    return dst;
}
const frames={};
function check(src,group,ref,aa=2){
    const r=age('check',src,group,...(ref?['--baseline',ref]:[]),...(aa===2?['--ssaa','2']:[]));
    assert(r.passed);
    frames[group]=r.shots.length;
    return r;
}
const mae=r=>r.shots.map(s=>s.inspection.baseline_mae);
const main=age('pack',actor,'river.json').stats;
const scene=read('river.json');
const lab=check(actor,'lab');
const shots=Object.fromEntries(lab.shots.map(s=>[s.name,s]));
const lod=['near','mid','far','return'].map(k=>shots[k].lod.scene[0]);
assert.deepEqual(lod.map(l=>l.level),[0,1,2,0]);
assert(lod[0].triangles>lod[1].triangles&&lod[1].triangles>lod[2].triangles);
assert.equal(digest('lab/near.png'),digest('lab/return.png'));
const packed=check('river.json','packed','lab');
assert(mae(packed).every(x=>x===0));
const {environment,width,height}=scene;
const cage=(src,name)=>{
    age('base-mesh',src,'river',name);
    const r=read(name+'/report.json');
    for(const key of ['boundary_edges','orientation_conflicts','non_manifold_edges','degenerate_quads'])assert.equal(r[key],0);
    assert.equal(Object.keys(r.landmarks).length,70);
    assert.equal(r.vertices-r.edges+r.quads,2);
    return {vertices:r.vertices,faces:r.quads,edges:r.edges,uv:r.uv_coordinates,bounds:r.bounds};
};
const high=cage(actor,'subdivision');
const variants=[], controls=[];
for(let i=0;i<3;i++){
    const v=structuredClone(scene),p=v.meshes.river;
    for (const key of ['action','expressions','portrait','anatomy','dynamics','cloth','lod'])delete p[key];
    p.groom.seed=47+i*7;
    p.face.hair=['crop','sweep','crop'][i];
    p.face.skin=[[0.39,0.179,0.102],[0.55,0.274,0.17],[0.62,0.325,0.216]][i];
    p.face.iris=[[0.11,0.08,0.038],[0.08,0.25,0.18],[0.09,0.17,0.25]][i];
    p.wardrobe.top_color=[[0.32,0.095,0.046],[0.035,0.18,0.215],[0.069,0.105,0.29]][i];
    p.skin_detail.size=1024;
    Object.assign(p.base_mesh,{stature:[0.91,1,1.09][i],shoulders:[0.91,1,1.14][i],pelvis:[1.09,1,0.96][i],
        mass:[-0.32,0.08,0.52][i],tone:[-0.33,0.17,0.82][i],face_width:[0.95,1,1.05][i],jaw:[0.9,1,1.08][i],subdivide:false});
    v.shots=scene.shots.filter(s=>['near','side','portrait'].includes(s.name));
    const src=atom('build'+i,v);
    variants.push(src);
    controls.push(cage(src,'body'+i));
    assert.equal(controls[i].faces,13378);
    if(i===1){
        check(src,'native');
        p.base_mesh.subdivide=true;
        check(atom('smooth',v),'smooth');
    }
}
assert.equal(high.faces,4*controls[0].faces);
assert(controls[0].bounds[1][1]<controls[1].bounds[1][1] && controls[1].bounds[1][1]<controls[2].bounds[1][1]);
const faces=controls.map((_,i)=>fs.readFileSync(file('body'+i+'/base.obj'),'utf8').split('\n').filter(s=>s.startsWith('f ')).join('\n'));
assert(faces.every(s=>s===faces[0]));
const stage={version:1,materials:{wall:{color:[0.023,0.051,0.063]},slate:{color:[0.045,0.08,0.11]},cyan:{emission:[0.1,0.68,0.72]},gold:{emission:[0.96,0.4,0.08]}},
    meshes:{pad:{kind:'cylinder',segments:64},line:{kind:'tube',segments:64,inner:0.491},bar:{kind:'box'}},
    root:[{mesh:'bar',material:'wall',position:[0,1.3,-1.74],scale:[15,8,0.12]},
        {mesh:'bar',material:'slate',position:[0,-0.15,0],scale:[15,0.12,12]},
        {mesh:'bar',material:'cyan',position:[0,0.1,-1.67],scale:[14,0.01,0.08]}],shots:[scene.shots[0]]};
for(let i=-1;i<=1;i++){
    stage.root.push({mesh:'pad',material:'slate',position:[1.25*i,-0.045,0],scale:[1.15,0.09,1.15]},
        {mesh:'line',material:i?'cyan':'gold',position:[1.25*i,0.001,0],scale:[1.075,0.002,1.075]});
}
const actors=variants.map((src,i)=>({id:'build'+i,asset:{source:src},position:[(i-1)*1.25,0,0],clip:'idle'}));
const crew={version:1,width:1440,height:900,environment:{...environment,shadow_radius:4},entities:[{id:'stage',asset:{source:atom('stage',stage)}},...actors],
    shots:[{name:'range',eye:[0.02,1.21,4.46],target:[0,0.99,0],fov:34,time:0.03,subjects:actors.map(v=>v.id)}]};
check(atom('sizes',crew),'sizes');
actors.forEach((actor,i)=>actor.clip=['walk','wave','squat'][i]);
crew.shots.push({...crew.shots[0],name:'motion',time:0.78,motion:true});
check(atom('crew',crew),'crew');

// Isolate secondary motion with identical skeletal poses. A static reference
// must differ from the simulated result in both close and back views.
const still=structuredClone(scene);
const p=still.meshes.river;
delete p.lod;
delete p.expressions;
delete p.action;
still.modules.river.clip='';
still.shots=[{...scene.shots.find(s=>s.name==='cape'),name:'cloth',time:0.16},{...scene.shots.find(s=>s.name==='side'),name:'hair',time:0.16}];
Object.assign(p.cloth,{wind:[5,0.7,-5]});
Object.assign(p.dynamics,{wind:[4.8,0.3,-3.1]});
check(atom('wind',still),'wind');
p.cloth.wind=[0,0,0];
p.dynamics.wind=[0,0,0];
const calm=check(atom('calm',still),'calm','wind');
assert(mae(calm).every(x=>x>0));

// glTF stores the rig, materials and target curves, not the runtime solver.
const baking=structuredClone(scene);
for (const key of ['cloth','dynamics','lod'])delete baking.meshes.river[key];
baking.shots=scene.shots.filter(s=>['portrait','vowel','round','near'].includes(s.name));
const baked=atom('baked',baking);
check(baked,'direct');
age('export-figure',baked,'river','river.static.glb');
age('rig','human','river.static.glb','river.glb');
const animation=age('validate','river.glb').stats;
const b=fs.readFileSync(file('river.glb'));
const gltf=JSON.parse(b.subarray(20,20+b.readUInt32LE(12)));
const channels=gltf.meshes[0].extras.targetNames;
assert.equal(channels.length,28);
assert.equal(gltf.animations.length,5);
const roundtrip=check(atom('reimport',{version:1,width,height,environment,shots:baking.shots,entities:[{id:'actor',asset:{source:'river.glb'},clip:'idle'}]}),'glb','direct');

let dialogue=null;
if(speech){
    age('visemes',resolve(speech),'track.json');
    const t=read('track.json');
    const cues=t.keys.slice(0,32);
    const open=cues.filter(c=>c.viseme!=='sil').sort((a,b)=>b.strength-a.strength)[0];
    const quiet=cues.find(c=>c.viseme==='sil');
    assert(quiet && open,'example expects initial silence and speech within 32 cues');
    const speechScene=structuredClone(baking);
    const h=speechScene.meshes.river;
    h.action={visemes:cues};
    delete h.expressions;
    speechScene.shots=[{...scene.shots[0],name:'quiet',time:quiet.time},{...scene.shots[0],name:'talk',time:open.time,motion:true}];
    check(atom('dialogue',speechScene),'speech');
    dialogue={duration:t.duration,keys:t.keys.length,usedInDemo:cues.length,sample:open};
}
const result={passed:true,adapter:lab.adapter,backend:lab.backend,frames,totalFrames:Object.values(frames).reduce((a,b)=>a+b,0),
    sourceBytes:size(actor),packedBytes:main.packed_bytes,staticBytes:size('river.static.glb'),glbBytes:size('river.glb'),
    controlTopologyMatched:true,controls,high,channels,clips:animation.clips.model,dialogue,lod,packedMae:mae(packed),glbMae:mae(roundtrip),
    secondaryMae:mae(calm),ssaa:lab.ssaa,renderSize:lab.render_size};
write('summary.json',result);
console.log(JSON.stringify(result));

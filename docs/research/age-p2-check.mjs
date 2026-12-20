// Reproducible P2 acceptance. Run with the release CLI and a new directory.
import fs from 'node:fs';
import {resolve,join,basename} from 'node:path';
import {execFileSync} from 'node:child_process';
import assert from 'node:assert/strict';
import {fileURLToPath} from 'node:url';

const [bin,dir]=process.argv.slice(2);
if (!dir) throw Error('usage: node age-p2-check.mjs <age-asset> <new-dir>');
const src=fileURLToPath(new URL('../../crates/autographics-prototype/examples/asset3d/',import.meta.url));
const out=resolve(dir);
fs.mkdirSync(out);
const file=n=>join(out,n);
const copy=p=>fs.copyFileSync(p,file(basename(p)),fs.constants.COPYFILE_EXCL);
copy(bin);
const recipe='human_p2.age3d.at';
copy(join(src,recipe));
const age=(...args)=>JSON.parse(execFileSync(file(basename(bin)),args,{cwd:out,encoding:'utf8'}));
const read=n=>JSON.parse(fs.readFileSync(file(n),'utf8'));
const bytes=n=>fs.statSync(file(n)).size;
const write=(n,v)=>fs.writeFileSync(file(n),JSON.stringify(v,null,2),{flag:'wx'});
const atom=(n,doc)=>{
    write(n+'.json',doc);
    age('convert',n+'.json',n+'.age3d.at');
    return n+'.age3d.at';
};
const pack=age('pack',recipe,'guide.json');
const guide=read('guide.json');
const first=age('check',recipe,'lab');
assert(first.passed);
const levels=Object.fromEntries(first.shots.map(s=>[s.name,s.lod.scene[0]]));
assert.deepEqual(['near','mid','far','return'].map(k=>levels[k].level),[0,1,2,0]);
assert(levels.near.triangles>levels.mid.triangles && levels.mid.triangles>levels.far.triangles);
assert(fs.readFileSync(file('lab/near.png')).equals(fs.readFileSync(file('lab/return.png'))));
const packed=age('check','guide.json','packed','--baseline','lab');
assert(packed.passed && packed.shots.every(s=>s.inspection.baseline_mae===0));
const textures={};
for (const n of [2048,4096]){
    const r=age('skin-bake',recipe,'guide',String(n),'skin'+n);
    const list=Object.values(r.images);
    assert.equal(list.length,3);
    assert(list.every(i=>i.bytes>0));
    textures[n]={pngBytes:list.reduce((sum,i)=>sum+i.bytes,0),gpuBytes:(4*n*n-1)*4};
}
age('export-figure',recipe,'guide','guide.static.glb');
age('rig','human','guide.static.glb','guide.glb');
const actor=age('validate','guide.glb');
assert.equal(actor.stats.clips.model.length,5);
const {width,height,environment}=guide;
const back=atom('reload',{version:1,width,height,environment,entities:[{id:'actor',asset:{source:'guide.glb'},clip:'idle'}],
    shots:guide.shots.filter(s=>['portrait','blink','parka'].includes(s.name))});
const reload=age('check',back,'reloaded','--baseline','lab');
assert(reload.passed);

const extra=structuredClone(guide);
Object.assign(extra.meshes.guide,{
    body:{height:1.72,shoulders:0.92,waist:0.93},
    face:{hair:'crop',skin:[0.3,0.122,0.068],hair_color:[0.045,0.019,0.01],jaw:0.88,iris:[0.22,0.12,0.03]},
    wardrobe:{top:'transit',pants:'cargo',shoes:'boots',top_color:[0.02,0.28,0.29],yoke_color:[0.04,0.08,0.11],accent_color:[0.8,0.69,0.42]},
    expressions:{phase:0.52}
});
extra.shots=[guide.shots.find(s=>s.name==='near')];
const alt=atom('transit',extra);
const floor={version:1,meshes:{box:{kind:'box'},rim:{kind:'tube',segments:64,inner:0.492},disc:{kind:'cylinder',segments:64}},
    materials:{wall:{color:[0.025,0.073,0.092]},deck:{color:[0.065,0.094,0.123]},strip:{emission:[0.13,0.84,1]}},
    root:[{mesh:'box',material:'wall',position:[0,2,-1.7],scale:[20,10,0.12]},
        {mesh:'box',material:'deck',position:[0,-0.18,0],scale:[20,0.16,16]},
        {mesh:'box',material:'strip',position:[0,0.1,-1.6],scale:[20,0.012,0.08]}],
    shots:extra.shots};
const entities=[{id:'stage',asset:{source:'stage.age3d.at'}}];
for (const [i,[id,source,clip]] of [[ 'transit',alt,'walk'],['guide',recipe,'wave'],['imported','guide.glb','squat']].entries()){
    const x=(i-1)*1.29;
    floor.root.push({mesh:'disc',material:'deck',scale:[1.2,0.1,1.2],position:[x,-0.05,0]},
        {mesh:'rim',material:'strip',scale:[1.13,0.002,1.13],position:[x,0.001,0]});
    entities.push({id,asset:{source},clip,position:[x,0,0],rotation:[0,-12*(i-1),0]});
}
atom('stage',floor);
const shots=[0,0.62,1].map((time,i)=>({name:['ready','wave','squat'][i],eye:[0.14,1.27,4.53],target:[0.06,0.943,0],fov:34,
    time,motion:i>0,subjects:['guide','transit','imported']}));
const crew=atom('crew',{version:1,width:1440,height:900,entities,shots,environment:{...environment,shadow_radius:4}});
const comparison=age('check',crew,'comparison');
assert(comparison.passed && comparison.stats.pbr_sets===1);
const bundle=age('bundle',crew,'bundle');
const roundtrip=age('check',bundle.entry,'bundled','--baseline','comparison');
assert(roundtrip.passed && roundtrip.shots.every(s=>s.inspection.baseline_mae===0));
const summary={passed:true,adapter:first.adapter,backend:first.backend,sourceBytes:bytes(recipe),packedBytes:pack.stats.packed_bytes,
    staticBytes:bytes('guide.static.glb'),animatedBytes:bytes('guide.glb'),clips:actor.stats.clips.model,
    textures,levels,additionalVertices:pack.stats.lod_vertices,additionalTriangles:pack.stats.lod_triangles,
    packedMae:packed.shots.map(s=>s.inspection.baseline_mae),glbMae:reload.shots.map(s=>s.inspection.baseline_mae),
    crewMae:roundtrip.shots.map(s=>s.inspection.baseline_mae),crew:comparison.stats.sources,
    totalFrames:[first,packed,reload,comparison,roundtrip].reduce((s,r)=>s+r.shots.length,0)};
write('summary.json',summary);
console.log(JSON.stringify(summary));

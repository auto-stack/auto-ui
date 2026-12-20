// node docs/research/age-human-check.mjs <age-asset> <fresh-folder> [Mannequiny source GLB]
// Rebuild locally. No network, npm packages or externally supplied motion library needed.
import {execFileSync} from 'node:child_process';
import {createHash} from 'node:crypto';
import {copyFileSync, mkdirSync, readFileSync, writeFileSync} from 'node:fs';
import {resolve} from 'node:path';
import {fileURLToPath} from 'node:url';
import assert from 'node:assert/strict';
import {load} from './age-motion-compare.mjs';

const [tool,dir,reference]=process.argv.slice(2);
assert(tool && dir,"Expected path to age-asset, new output directory and optional GDQuest GLB");
const file=n=>resolve(dir,n);
mkdirSync(file('.'));
const age=(...args)=>JSON.parse(execFileSync(resolve(tool),args,{encoding:"utf8",maxBuffer:16<<20}));
const save=(name,data)=>writeFileSync(file(name),typeof data==='string'?data:JSON.stringify(data,null,2)+'\n',{flag:'wx'});
const lab=file('human_lab.age3d.at');
copyFileSync(fileURLToPath(new URL('../../crates/autographics-prototype/examples/asset3d/human_lab.age3d.at',import.meta.url)),lab);

function render(input,name,baseline){
  const report=age('check',input,file(name),...(baseline?['--baseline',file(baseline)]:[]));
  assert(report.passed);
  for(const shot of report.shots){
    if(baseline)assert(shot.inspection.baseline_mae<=0.0001,shot.name);
    for(const pixels of Object.values(shot.subjects))assert(pixels>=5000,shot.name+' insufficient coverage');
  }
  return report;
}

function soles(path,info,name){
  // Evaluate the actual exported mesh at every key and midpoint, not just ankle markers.
  const anim=load(path,name), [{p,xyz}]=anim.parts;
  const markers=['left_boot','right_boot'].map(id=>{
    const region=info.regions.find(r=>r.name===id);
    const ids=Array.from({length:region.count},(_,k)=>k+region.first).filter(i=>Math.abs(p[i][1])<1e-7);
    assert(ids.length>30,id);
    return ids;
  });
  const stride=name==='walk'?0.55*info.landmarks.pelvis[1]/0.936:0;
  const times=anim.times.flatMap((t,i,a)=>i?[(a[i-1]+t)/2,t]:[t]);
  let maxTravel=0,maxHeight=0,maxClearance=0,samples=0;
  for(const t of times){
    anim.evaluate(t);
    for(let side=0;side<2;side++){
      const u=t/anim.info.duration_s;
      const stance=stride===0 || (side===0?u<=0.5000001:u>=0.4999999);
      const forward=stride*(0.25+side*0.5-u);
      for(const i of markers[side]){
        const h=xyz[3*i+1];
        maxClearance=Math.max(maxClearance,h);
        if(!stance)continue;
        const [x,,z]=p[i];
        maxTravel=Math.max(maxTravel,Math.hypot(xyz[i*3]-x,xyz[i*3+2]-z-forward));
        maxHeight=Math.max(maxHeight,Math.abs(h));
        samples++;
      }
    }
  }
  const result={action:name,keys:anim.times.length,times:times.length,stance_vertex_samples:samples,
    cycle_travel_m:stride,max_stance_error_mm:maxTravel*1000,max_height_error_mm:maxHeight*1000,
    peak_clearance_mm:1000*maxClearance};
  assert(maxTravel<0.02 && maxHeight<0.005 && (!stride || maxClearance>0.06),JSON.stringify(result));
  return result;
}
const first=render(lab,'lab');
const packed=file('lab.age3d.json');
age('pack',lab,packed);
const baseline=render(packed,'packed','lab');
const summary={
  adapter:first.adapter,backend:first.backend,actors:first.stats.animated_instances,
  bones:first.stats.bones,triangles:first.stats.instanced_triangles,vertices:first.stats.skin_vertices,
  packed_bytes:readFileSync(packed).length,shots:first.shots.length,
  max_mae:Math.max(...baseline.shots.map(s=>s.inspection.baseline_mae)),models:[]
};
assert.equal(summary.actors,6);
mkdirSync(file('exports'));
for(const id of ['nora_field','kai_field','ari_transit']){
  const stem=file('exports/'+id), model=stem+'.glb';
  age('export-figure',lab,id,stem+'.static.glb');
  age('rig','human',stem+'.static.glb',model);
  const geometry=age('mesh-audit',model);
  const budget=age('motion-budget',model);
  save('exports/'+id+'.mesh.json',geometry);
  save('exports/'+id+'.motion.json',budget);
  const p=geometry.primitives[0];
  assert(!p.uv.reuse_hint && !p.uv.zero_area_triangles && !p.weights.abnormal_vertices);
  assert(!p.degenerate_triangles && !p.by_position.non_manifold_edges && !p.unused_vertices);
  assert(budget.fits && budget.joints_per_skin===70 && budget.clip_count===5);
  assert(age('validate',model).passed);
  summary.models.push({id,vertices:p.vertices,triangles:p.triangles,bones:budget.joints_per_skin,
    channels:budget.channels,samples:budget.samples,warnings:geometry.warnings,uv:p.uv,
    footing:['walk','squat'].map(action=>soles(model,geometry.bindings[0].hints,action))});
}

if(reference){
  const digest=createHash('sha256').update(readFileSync(reference)).digest('hex');
  assert.equal(digest,'6b0273d9e8eef159aee9cbc0e75752bbe6abbea56fbcb1a8534e6173f80dda3c','Expected GDQuest Mannequiny fixture');
  mkdirSync(file('shared'));
  const credit=[
    '# Mannequiny','',
    'Copyright (c) 2020 GDQuest and contributors (https://www.gdquest.com/)',
    '[Source](https://github.com/gdquest-demos/godot-3d-mannequin/issues/19#issuecomment-582235299)',
    'from godot-demo-projects/3d/ragdoll_physics/characters/mannequiny.glb.',
    'Licensed under [CC BY 4.0](https://creativecommons.org/licenses/by/4.0/).',
    'AGE reduces the animation keys, separates the motion library, and renders two tinted instances.',
    ''
  ].join('\n');
  save('shared/CREDITS.md',credit);
  const library=age('motion-library',reference,file('shared/actors'));
  assert.equal(library.clip_count,10);
  assert(library.total_bytes<library.source_bytes);
  save('library.json',library);
  const motion='actors/model.agemotion';
  const src=JSON.parse(readFileSync(packed,'utf8'));
  const actor='kai_field';
  const {paint,deck,light,fabric}=src.materials;
  const {block,disc,inlay}=src.meshes;
  const convert=(name,value)=>{
    save(name+'.json',value);
    age('convert',file(name+'.json'),file('shared/'+name+'.age3d.at'));
  };
  const baseDoc={version:1,shots:[{name:'main',eye:[0,1,3],target:[0,0.9,0],fov:39}]};
  const layout=[-1.35,0,1.35].map(x=>({module:'pedestal',position:[x,0,0]}));
  convert('deck',{...baseDoc,materials:{paint,deck,light},meshes:{block,disc,inlay},
    modules:{pedestal:src.modules.pedestal},root:[...layout,...src.root.filter(r=>r.mesh)]});
  convert('kai',{...baseDoc,materials:{fabric},meshes:{[actor]:src.meshes[actor]},rigs:{[actor]:src.rigs[actor]},
    modules:{[actor]:src.modules[actor]},root:[{module:actor}]});
  const shot={eye:[0.17,1.35,4.43],target:[0,0.93,0],fov:34,subjects:['lead','rest','runner']};
  convert('entities',{version:1,width:1440,height:960,
    entities:[
      {id:'deck',asset:{source:'deck.age3d.at'}},
      {id:'lead',asset:{source:'kai.age3d.at'},clip:'wave',joint_rotations:{left_eye:[0,-5,0],right_eye:[0,-5,0],right_index_proximal:[0,0,24]}},
      {id:'rest',asset:{source:motion},position:[-1.35,0.005,0],clip:'idle_root.001',tint:[0.35,0.62,0.83]},
      {id:'runner',asset:{source:motion},position:[1.5,0.214,-0.2],rotation:[0,-23,0],clip:'run_root.001',tint:[0.88,0.48,0.22]}],
    environment:{...src.environment,lights:[{position:[0.1,2.23,-1.48],color:[0.34,0.76,1],energy:16,distance:5}]},
    shots:[{...shot,name:'ready',time:0.11},{...shot,name:'moving',motion:true,time:0.46}]});
  const entry=file('shared/entities.age3d.at');
  const world=render(entry,'comparison');
  save('comparison/CREDITS.md',credit);
  assert.equal(world.stats.motion_libraries,1);
  assert.equal(world.stats.motion_clips,10);
  assert(world.stats.cache_hits>=1);
  const pack=age('bundle',entry,file('bundle'));
  save('bundle/CREDITS.md',credit);
  const reloaded=render(pack.entry,'reloaded','comparison');
  save('reloaded/CREDITS.md',credit);
  summary.shared={...library,instances:2,unique_libraries:world.stats.motion_libraries,
    cache_hits:world.stats.cache_hits,max_mae:Math.max(...reloaded.shots.map(s=>s.inspection.baseline_mae))};
}
summary.passed=true;
save('summary.json',summary);
console.log(JSON.stringify({passed:true,out:resolve(dir),actors:summary.actors,shots:summary.shots,
  packed_bytes:summary.packed_bytes,max_mae:summary.max_mae,shared_bytes:summary.shared?.total_bytes,
  max_slide_mm:Math.max(...summary.models.flatMap(m=>m.footing.map(x=>x.max_stance_error_mm))),
  max_height_mm:Math.max(...summary.models.flatMap(m=>m.footing.map(x=>x.max_height_error_mm)))},null,2));

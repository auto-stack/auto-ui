// Rebuild into a fresh directory. Requires local AGE CLI and Node, no npm packages.
// Optional third argument is the CC BY 4.0 GDQuest Mannequiny fixture (see CHARACTER.md).
import { execFileSync } from "node:child_process";
import { createHash } from "node:crypto";
import { mkdirSync, readFileSync, writeFileSync } from "node:fs";
import { join, resolve } from "node:path";
import { fileURLToPath } from "node:url";
import assert from "node:assert/strict";

const [cli, destination, fixture] = process.argv.slice(2);
if (!cli || !destination) throw Error("usage: node age-character-check.mjs <age-asset> <new-output-dir> [mannequiny.glb]");
const base = fileURLToPath(new URL(".",import.meta.url));
const lab = resolve(base, "../../crates/autographics-prototype/examples/asset3d/character_lab.age3d.at");
const out = resolve(destination);
const file = name => join(out,name);
const save = (name, data) => writeFileSync(file(name), typeof data==="string" ? data : JSON.stringify(data,null,2)+"\n",{flag:"wx"});
const run = (exe,...args) => JSON.parse(execFileSync(exe,args,{encoding:"utf8", maxBuffer:16<<20}));
const age = (...args) => run(resolve(cli),...args);
const probe = (script,...args) => run(process.execPath,join(base,script),...args);
const check = (asset,name,baseline) => {
  const report = age("check",asset,file(name),...(baseline ? ["--baseline",file(baseline)] : []));
  assert(report.passed, name);
  for (const shot of report.shots) {
    if (baseline) assert(shot.inspection.baseline_mae <= 0.0001,shot.name);
    for (const [id,n] of Object.entries(shot.subjects)) {
      assert(n >= 5000,shot.name+" missing or too small: "+id);
    }
  }
  return report;
};
mkdirSync(out);
mkdirSync(file("models"));
const summary = {};
const direct = check(lab,"lab");
assert.equal(direct.stats.animated_instances,6);
const packed = file("lab.age3d.json");
age("pack",lab,packed);
const restored = check(packed,"packed","lab");
summary.lab = {adapter:direct.adapter, backend:direct.backend, actors:direct.stats.animated_instances,
  packed_bytes:readFileSync(packed).length, shots:direct.shots.length,
  max_mae:Math.max(...restored.shots.map(s => s.inspection.baseline_mae))};
for (const kind of ["humanoid","quadruped","vehicle"]) {
  const stem = file("models/"+kind);
  age("figure",kind,stem+".static.glb");
  age("rig",kind,stem+".static.glb",stem+".glb");
  const mesh = age("mesh-audit",stem+".glb");
  save("models/"+kind+".mesh.json",mesh);
  for (const p of mesh.primitives) assert.equal(p.weights.abnormal_vertices,0);
}
const audit=probe("age-character-audit.mjs",file("models"));
save("metrics.json",audit);
for (const actor of audit) {
  assert(actor.maxRestErrorMm<0.1 && actor.maxWeightSumError<1e-4);
}
const person=audit.find(m=>m.name==="humanoid");
for (const clip of person.clips) {
  assert.equal(Object.keys(clip.partsMeasured).length,3);
  for (const part of Object.values(clip.partsMeasured)) assert(part.maxChangeMm<0.1);
}
assert(audit.find(m=>m.name==="vehicle").clips[0].peakEdgeChangeMaxPct<0.001);
summary.human = {max_rest_error_mm:person.maxRestErrorMm, clips:person.clips};
const sample=file("models/rescue.static.glb");
age("export-figure",lab,"rescue_core",sample);
const atlas = age("mesh-audit",sample);
save("models/rescue.mesh.json",atlas);
assert.equal(atlas.primitives[0].uv.reuse_hint,false);
assert.equal(atlas.primitives[0].uv.zero_area_triangles,0);
const hints=file("equipment.at");
save("equipment.at",atlas.bindings[0].hints);
age("rig","humanoid",sample,file("models/rescue.glb"),hints);
age("validate",file("models/rescue.glb"));

if (fixture) {
  const sha=createHash("sha256").update(readFileSync(fixture)).digest("hex");
  assert.equal(sha,"6b0273d9e8eef159aee9cbc0e75752bbe6abbea56fbcb1a8534e6173f80dda3c","expected the documented GDQuest source");
  mkdirSync(file("mixed"));
  const credits = [
    "# Mannequiny",
    "",
    "Copyright (c) 2020 GDQuest and contributors (https://www.gdquest.com/)",
    "Licensed under [CC BY 4.0](https://creativecommons.org/licenses/by/4.0/).",
    "[Source](https://github.com/gdquest-demos/godot-3d-mannequin/issues/19#issuecomment-582235299)",
    "from godot-demo-projects/3d/ragdoll_physics/characters/mannequiny.glb.",
    "AGE retains one action per copy and reduces animation keys. The model is also shown in the rendered comparisons.",
    "",
  ].join("\n");
  save("mixed/CREDITS.md",credits);
  const budget=age("motion-budget",fixture);
  save("source.motion.json",budget);
  save("source.mesh.json",age("mesh-audit",fixture));
  assert.equal(budget.fits,false);
  assert.equal(budget.clip_count,10);
  const clip="run_root.001";
  const runner=file("mixed/runner.glb");
  age("optimize-motion",fixture,runner,"--clip",clip);
  const after=age("motion-budget",runner);
  assert.equal(after.fits,true);
  age("validate",runner);
  save("runner.motion.json",after);
  const delta=probe("age-motion-compare.mjs",resolve(fixture),runner,clip);
  assert(delta.passed);
  save("run-compare.json",delta);
  summary.reference = {clips:budget.clip_count,channels:budget.channels,samples:budget.samples,
    after_reduction_all_channels:budget.retained_channels,run:delta};

  // Asset paths stay local to the generated world. Convert back to editable Atom.
  age("convert",lab,file("source.json"));
  const src=JSON.parse(readFileSync(file("source.json"),"utf8"));
  const atom = (name,value) => {
    save(name+".json",value);
    age("convert",file(name+".json"),file("mixed/"+name+".age3d.at"));
  };
  const standalone={version:1,shots:[{name:"front",eye:[0,1.18,3.25],target:[0,0.9,0],fov:40}]};
  const id="survey_core";
  atom("survey",{...standalone,meshes:{[id]:src.meshes[id]},materials:{shell:src.materials.shell},
    rigs:{[id]:src.rigs[id]},modules:{[id]:src.modules[id]},root:[{module:id}]});
  const {block,base:disc,ring}=src.meshes;
  const {line,slate,floor}=src.materials;
  atom("stage",{...standalone,meshes:{block,base:disc,ring},materials:{line,slate,floor},
    modules:{dock:src.modules.dock},root:[...src.root.filter(n=>n.mesh),
      ...[-1.62,0,1.62].map(x=>({module:"dock",position:[x,0,0]}))]});
  age("rig","humanoid",sample,file("mixed/rescue.glb"));
  const overview={eye:[0.5,1.36,4.8],target:[0.08,0.91,0],fov:33,subjects:["survey","runner","rescue"]};
  // The Blender action has a low point below its origin. Move the instance
  // once, never the skeleton or the original animation curves.
  const lift=Math.ceil(-1000*delta.optimized_bounds_m.min[1])/1000;
  atom("entities",{version:1,width:1600,height:900,entities:[
      {id:"deck",asset:{source:"stage.age3d.at"}},
      {id:"survey",asset:{source:"survey.age3d.at"},position:[-1.62,0,0],clip:"walk",phase:0.3},
      {id:"runner",asset:{source:"runner.glb"},clip,position:[0.16,lift,-0.2],rotation:[0,-24,0]},
      {id:"rescue",asset:{source:"rescue.glb"},position:[1.62,0,0],clip:"wave",phase:0.25}],
    environment:{...src.environment,lights:[
      {position:[0,1.7,-1.12],energy:20,color:[0.16,0.58,1],distance:5},
      {position:[-1.2,2.8,1.7],energy:6,color:[1,0.83,0.7],distance:5}]},
    shots:[{...overview,name:"lineup",time:0.11},{...overview,name:"action",time:0.46,motion:true},
      {name:"reference",eye:[1.6,1.4,2.45],target:[0,0.88,0],fov:39,time:0.28,subjects:["runner"]},
      {name:"reference_move",eye:[1.6,1.4,2.45],target:[0,0.88,0],fov:39,time:0.53,subjects:["runner"],motion:true}]});
  const entry=file("mixed/entities.age3d.at");
  const mixed=check(entry,"comparison");
  save("comparison/CREDITS.md",credits);
  summary.comparison={shots:mixed.shots.map(({name,subjects})=>({name,subjects})),sources:mixed.stats.sources};
}
summary.passed=true;
save("summary.json",summary);
console.log(JSON.stringify({passed:true,output:out,lab:summary.lab,reference:summary.reference?.run.max_error_mm},null,2));

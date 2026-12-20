// Accept a local copy of the GDQuest Mannequiny fixture used by the AGE motion tests.
// Keep all three material primitives, but remove the rig, weights and animations
// before feeding the rest mesh to AGE. An optional set of measured landmarks
// aligns the humanoid template to this particular mannequin's segmented limbs.
import fs from 'node:fs';
import { join, resolve } from 'node:path';
import { execFileSync } from 'node:child_process';
import assert from 'node:assert/strict';

const [exe, source, out] = process.argv.slice(2);
if (!out) throw Error('usage: node age-p2-external.mjs <age-asset> <mannequiny.glb> <new-dir>');
const age = (...args) => JSON.parse(execFileSync(resolve(exe), args, {encoding:'utf8'}));
const write = (name, data) => fs.writeFileSync(join(out,name), data, {flag:'wx'});
const input=fs.readFileSync(source);
const len=input.readUInt32LE(12);
const gltf=JSON.parse(input.subarray(20,20+len));
assert.equal(gltf.meshes[0].name,'bony_body.002');
assert.equal(gltf.meshes[0].primitives.length,3);
fs.mkdirSync(out);
const credits = `# Mannequiny

Copyright (c) 2020 GDQuest and contributors (https://www.gdquest.com/)
[Source](https://github.com/gdquest-demos/godot-3d-mannequin/issues/19#issuecomment-582235299)
from godot-demo-projects/3d/ragdoll_physics/characters/mannequiny.glb.
Licensed under [CC BY 4.0](https://creativecommons.org/licenses/by/4.0/).
AGE removes the original skin and clips, simplifies the static geometry, and
rebinds two copies with surface and voxel-assisted weights for comparison.
`;
write('CREDITS.md',credits);
const parts=[], accessors=[], bufferViews=[];
let total=0;
function copy(index) {
    const a=gltf.accessors[index], v=gltf.bufferViews[a.bufferView];
    const start=28+len+(v.byteOffset||0);
    const bytes=Buffer.alloc(Math.ceil(v.byteLength/4)*4);
    input.copy(bytes,0,start,start+v.byteLength);
    parts.push(bytes);
    const view=bufferViews.push({...v,byteOffset:total})-1;
    total+=bytes.length;
    return accessors.push({...a,bufferView:view})-1;
}
const primitives=gltf.meshes[0].primitives.map(p=>({
    attributes:Object.fromEntries(['POSITION','NORMAL','TEXCOORD_0','COLOR_0'].map(k=>[k,copy(p.attributes[k])])),
    indices:copy(p.indices),material:p.material
}));
const doc={asset:{version:'2.0',copyright:'GDQuest and contributors, CC BY 4.0, modified by AGE'},
    scene:0,scenes:[{nodes:[0]}],nodes:[{mesh:0}],meshes:[{primitives}],materials:gltf.materials,
    buffers:[{byteLength:total}],accessors,bufferViews};
const raw=Buffer.from(JSON.stringify(doc));
const json=Buffer.alloc(Math.ceil(raw.length/4)*4,32);
raw.copy(json);
const u32=v=>{const b=Buffer.alloc(4); b.writeUInt32LE(v); return b};
write('rest.glb',Buffer.concat([Buffer.from('glTF'),u32(2),u32(28+json.length+total),u32(json.length),Buffer.from('JSON'),json,u32(total),u32(0x004e4942),...parts]));
const topo=age('topology',join(out,'rest.glb'),join(out,'reduced.glb'),'0.75');
assert(topo.output_triangles < topo.input_triangles);
write('topology.json', JSON.stringify(topo,null,2));
const modes=['geodesic','voxel_geodesic'];
const landmarks={chest:[0,1.41,0], neck:[0,1.49,-0.018],head:[0,1.57,0]};
for (const [side,sign] of [['left',1],['right',-1]]) {
    for (const [name,x,y,z] of [
        ['upper_arm',0.1744,1.433,-0.0167],['forearm',0.4363,1.43,-0.0112],
        ['hand',0.6436,1.43,-0.0091],['hand_tip',0.807,1.43,0],
        ['thigh',0.102,0.921,0.01],['shin',0.136,0.533,0],
        ['foot',0.1814,0.1098,-0.04],['toe_tip',0.195,0.026,0.177]
    ]) landmarks[side+'_'+name]=[sign*x,y,z];
}
write('landmarks.json', JSON.stringify(landmarks,null,2));
const hints = process.argv.includes('--calibrated') ? [join(out,'landmarks.json')] : [];
const entities=[];
for (const [i,mode] of modes.entries()) {
    const file=join(out,mode+'.glb');
    age('rig','humanoid',join(out,'reduced.glb'),file,...hints,'--skin',mode);
    const report=age('mesh-audit',file);
    write(mode+'.json',JSON.stringify(report,null,2));
    const clips=Object.values(age('validate',file).stats.clips)[0];
    const clip=clips.includes('wave')?'wave':clips[0];
    entities.push({id:mode,asset:{source:mode+'.glb'},clip,position:[i?0.83:-0.83,0,0],tint:i?[0.5,0.8,1]:[1,0.67,0.28]});
}
const shots=[0,0.65].map((time,i)=>({name:i?'pose':'start',eye:[0,1.2,3.65],target:[0,1,0],time,fov:36,motion:!!i,subjects:modes}));
write('compare.json',JSON.stringify({version:1,width:1200,height:800,entities,shots},null,2));
const result=age('check',join(out,'compare.json'),join(out,'frames'));
assert(result.passed);
console.log(JSON.stringify({triangles:[topo.input_triangles,topo.output_triangles],entities,passed:result.passed}));

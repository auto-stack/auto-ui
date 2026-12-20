// End-to-end local test. The supplied source, if any, is never modified.
// node age-p4-retopo.mjs <age-asset> <new-directory> [static-t-pose.glb]
import assert from 'node:assert/strict';
import { spawnSync } from 'node:child_process';
import fs from 'node:fs';
import { dirname, join, resolve } from 'node:path';
import { createInterface } from 'node:readline';

const [exe, directory, external, ...rest] = process.argv.slice(2);
if (!directory || rest.length) throw Error('Expected <age-asset> <new-directory> [static-t-pose.glb]');
const root = resolve(directory);
const at = (...names) => join(root, ...names);
const json = (...names) => JSON.parse(fs.readFileSync(at(...names), 'utf8'));
const save = (file, value) => fs.writeFileSync(at(file), JSON.stringify(value, null, 2), {flag: 'wx'});
const age = (...args) => {
    const p = spawnSync(resolve(exe), args, {encoding: 'utf8', windowsHide: true, maxBuffer: 16 << 20});
    if (p.error) throw p.error;
    if (p.status !== 0) throw Error(`age-asset ${args[0]} failed (${p.status})\n${p.stderr}\n${p.stdout}`);
    return JSON.parse(p.stdout);
};

function glb(path) {
    assert(fs.statSync(path).size <= 128 << 20, 'GLB over 128 MiB');
    const bytes = fs.readFileSync(path);
    assert.equal(bytes.toString('ascii', 0, 4), 'glTF');
    assert.equal(bytes.readUInt32LE(4), 2);
    assert.equal(bytes.readUInt32LE(8), bytes.length);
    assert.equal(bytes.toString('ascii', 16, 20), 'JSON');
    const end = 20 + bytes.readUInt32LE(12);
    assert(end <= (4 << 20) + 20 && end + 8 <= bytes.length);
    assert.equal(bytes.readUInt32LE(end + 4), 0x004e4942);
    assert.equal(end + 8 + bytes.readUInt32LE(end), bytes.length);
    return {doc: JSON.parse(bytes.toString('utf8', 20, end)), bin: bytes.subarray(end + 8)};
}

function stripHints(path) {
    const {doc, bin} = glb(path);
    assert.equal(doc.meshes.length, 1, 'The binding test expects one mesh');
    for (const mesh of doc.meshes) {
        if (mesh.extras) {
            delete mesh.extras.age_binding_v1;
            delete mesh.extras.age_human_v1;
        }
    }
    const text = Buffer.from(JSON.stringify(doc));
    const padded = Math.ceil(text.length / 4) * 4;
    const header = Buffer.alloc(28 + padded, 32);
    header.write('glTF');
    header.writeUInt32LE(2, 4);
    header.writeUInt32LE(header.length + bin.length, 8);
    header.writeUInt32LE(padded, 12);
    header.write('JSON', 16);
    text.copy(header, 20);
    header.writeUInt32LE(bin.length, 20 + padded);
    header.writeUInt32LE(0x004e4942, 24 + padded);
    fs.writeFileSync(at('rest.glb'), Buffer.concat([header, bin]), {flag: 'wx'});
}

// Check chart spacing and signed polygon areas independently of AGE's report.
// The atlas coordinates are always packed f32 VEC2. Intersecting projected
// polygons cannot have a separating edge of either convex polygon.
function checkAtlas(path, report) {
    const {doc, bin} = glb(path);
    const charts = [];
    const lo = [Infinity,Infinity,Infinity], hi = lo.map(x => -x);
    let faces = 0, area = 0, vertices = 0;
    const separate = (p, q) => p.some(([x,y], i) => {
        const [u,v] = p[(i+1)%4];
        return q.every(([a,b]) => (u-x)*(b-y) - (v-y)*(a-x) <= 1e-14);
    });
    for (const p of doc.meshes[0].primitives) {
        const pos = doc.accessors[p.attributes.POSITION];
        for (let k=0;k<3;k++) {
            lo[k] = Math.min(lo[k], pos.min[k]);
            hi[k] = Math.max(hi[k], pos.max[k]);
        }
        const offset = a => (doc.bufferViews[a.bufferView].byteOffset ?? 0) + (a.byteOffset ?? 0);
        const uv = doc.accessors[p.attributes['TEXCOORD_'+report.uv_set]];
        assert.equal(uv.type,'VEC2');
        assert.equal(uv.componentType,5126);
        assert.equal(uv.count,pos.count);
        vertices += uv.count;
        const first = offset(uv);
        const point = i => [bin.readFloatLE(first+8*i),bin.readFloatLE(first+8*i+4)];
        const indices = doc.accessors[p.indices];
        const size = ({5121:1,5123:2,5125:4})[indices.componentType];
        const base = offset(indices);
        assert.equal(indices.count%6,0);
        const links = Uint32Array.from({length:uv.count}, (_,i) => i);
        const find = i => {
            while (links[i]!==i) {links[i]=links[links[i]]; i=links[i];}
            return i;
        };
        const read = i => bin.readUIntLE(base+i*size,size);
        for (let k=0;k<indices.count;k+=6) {
            const [a,b,c,d,e,f] = [0,1,2,3,4,5].map(i => read(k+i));
            assert(a<uv.count && b<uv.count && c<uv.count && f<uv.count);
            assert(a===d && c===e,'GLB diagonal differs from OBJ diagonal 0–2');
            for (const v of [b,c,f]) links[find(v)]=find(a);
        }
        const sections = new Map();
        for (let k=0;k<indices.count;k+=6) {
            const root = find(read(k));
            const chart = sections.get(root) ?? {x:Infinity,y:Infinity,u:-Infinity,v:-Infinity,polys:[]};
            const poly = [0,1,2,5].map(i => point(read(k+i)));
            for (const [x,y] of poly) {
                assert(x>=report.padding-1e-6 && y>=report.padding-1e-6 &&
                    x<=1-report.padding+1e-6 && y<=1-report.padding+1e-6,'missing UV border');
                chart.x=Math.min(chart.x,x); chart.y=Math.min(chart.y,y);
                chart.u=Math.max(chart.u,x); chart.v=Math.max(chart.v,y);
            }
            const [x,y] = poly[0];
            for (const i of [1,2]) {
                const [a,b]=poly[i], [c,d]=poly[i+1];
                const signed = (a-x)*(d-y)-(b-y)*(c-x);
                assert(signed>0,'inverted or collapsed UV triangle');
                area += signed*0.5;
            }
            for (const other of chart.polys) {
                assert(separate(poly,other) || separate(other,poly),'overlap inside UV chart');
            }
            chart.polys.push(poly);
            sections.set(root,chart);
            faces++;
        }
        for (const {x,y,u,v} of sections.values()) charts.push({x,y,u,v});
    }
    assert.equal(charts.length,report.charts);
    assert.equal(vertices,report.output_vertices);
    assert.equal(faces,report.quads);
    assert(area>0 && area<=1.00001 && Math.abs(area-report.uv_area)<1e-5);
    charts.sort((a,b) => a.x-b.x);
    const gap=report.padding*2-1e-6;
    for (let i=0;i<charts.length;i++) {
        const a=charts[i];
        for (let j=i+1;j<charts.length && charts[j].x<a.u+gap;j++) {
            const b=charts[j];
            assert(a.v+gap<=b.y || b.v+gap<=a.y,'insufficient space between UV charts');
        }
    }
    return {lo,hi,area};
}

async function checkObj(path, report) {
    const counts=[0,0,0];
    let faces=0;
    const lines=createInterface({input:fs.createReadStream(path),crlfDelay:Infinity});
    for await (const line of lines) {
        const [op,...fields]=line.trim().split(/\s+/);
        const i=['v','vt','vn'].indexOf(op);
        if (i>=0) {
            assert.equal(fields.length,i===1?2:3);
            assert(fields.every(x=>Number.isFinite(Number(x))));
            counts[i]++;
        } else if (op==='f') {
            assert.equal(fields.length,4,'non-quad OBJ face');
            for (const field of fields) {
                const ids=field.split('/').map(Number);
                assert.equal(ids.length,3);
                assert(ids.every((n,k)=>Number.isInteger(n) && n>0 && n<=counts[k]));
            }
            faces++;
        }
    }
    assert.equal(faces,report.quads);
    assert.equal(counts[1],report.output_vertices);
}

fs.mkdirSync(dirname(root),{recursive:true});
fs.mkdirSync(root);
if (!external) age('figure','humanoid',at('template.glb'));
stripHints(external ? resolve(external) : at('template.glb'));
const clean=age('mesh-audit',at('rest.glb'));
assert.deepEqual(clean.bindings,[]);
const report=age('retopo',at('rest.glb'),at('retopo'),'--all-quads');
assert.deepEqual(report,json('retopo','report.json'));
assert.equal(report.format,'age.retopo.v1');
assert.equal(report.input_triangles,clean.triangles);
assert.equal(report.all_quads,true);
assert.equal(report.triangles,0);
assert(report.quads>0 && report.output_triangles===2*report.quads);
assert.equal(report.clean_triangles,report.paired_quads*2+report.unpaired_triangles);
const mesh=at('retopo','mesh.glb');
assert.equal(report.glb_bytes,fs.statSync(mesh).size);
assert.equal(report.obj_bytes,fs.statSync(at('retopo','mesh.obj')).size);
const {lo,hi,area}=checkAtlas(mesh,report);
await checkObj(at('retopo','mesh.obj'),report);
assert(report.anatomy.supported,report.anatomy.reason);
assert(report.anatomy.confidence>0 && report.anatomy.confidence<=1);
const landmarks=json('retopo','landmarks.json');
assert.equal(Object.keys(landmarks).length,22);
for (const point of Object.values(landmarks)) {
    assert.equal(point.length,3);
    assert(point.every((v,k)=>Number.isFinite(v)&&v>=lo[k]-1e-5&&v<=hi[k]+1e-5));
}
assert(landmarks.left_hand[0]>landmarks.left_forearm[0] && landmarks.right_hand[0]<landmarks.right_forearm[0]);
assert(landmarks.head[1]>landmarks.chest[1] && landmarks.pelvis[1]>landmarks.left_shin[1]);
age('rig','humanoid',mesh,at('actor.glb'),at('retopo','landmarks.json'),'--skin','geodesic');
const audit=age('mesh-audit',at('actor.glb'));
assert.equal(audit.triangles,report.output_triangles);
assert(audit.primitives.every(p=>p.weights.skinned && p.weights.abnormal_vertices===0));
save('mesh-audit.json',audit);
const validation=age('validate',at('actor.glb'));
assert(Object.values(validation.stats.clips).flat().includes('walk'));
const scale=1.8/(hi[1]-lo[1]);
const position=lo.map((v,k)=>-scale*(k===1?v:(v+hi[k])/2));
const actor={id:'actor',asset:{source:'actor.glb'},clip:'walk',position,scale:[scale,scale,scale]};
const shots=[0,0.6].map((time,i)=>({name:i?'stride_b':'stride_a',time,
    eye:[1.9,1.28,3.36],target:[0,0.94,0],fov:34,subjects:['actor'],motion:i===1}));
save('entities.age3d.json',{version:1,width:1024,height:1024,entities:[actor],shots});
const qa=age('check',at('entities.age3d.json'),at('check'),'--ssaa','2');
assert(qa.passed && qa.shots.length===2);
assert.deepEqual(qa.render_size,[2048,2048]);
assert(qa.shots.every(s=>s.subjects.actor>0 && s.inspection.failures.length===0));
assert(qa.shots[1].inspection.motion_fraction>0);
const summary={source:external ?? 'AGE humanoid',hintsRemoved:true,quads:report.quads,
    charts:report.charts,uvArea:area,landmarkConfidence:report.anatomy.confidence,
    skin:'geodesic',adapter:qa.adapter,poses:qa.shots.map(s=>s.file),motion:qa.shots[1].inspection.motion_fraction};
save('summary.json',summary);
console.log(JSON.stringify(summary,null,2));

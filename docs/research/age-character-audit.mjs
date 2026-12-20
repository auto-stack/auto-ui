// Read-only probe for the three uncompressed, sampled GLBs written by AGE rig_glb.rs.
// Deliberately narrow fixture assumptions. This is neither an importer nor a renderer.
import assert from "node:assert/strict";
import { createHash } from "node:crypto";
import { readFileSync } from "node:fs";
import { join } from "node:path";
import { fileURLToPath } from "node:url";

const dir = process.argv[2] ?? fileURLToPath(new URL("../../artifacts/age-asset-rig-models/", import.meta.url));
const distance = (p, i, j) => Math.hypot(p[i][0]-p[j][0], p[i][1]-p[j][1], p[i][2]-p[j][2]);
const round = x => Number(x.toFixed(6));

function fixture(bytes) {
  assert.equal(bytes.toString("ascii", 0, 4), "glTF");
  assert.equal(bytes.readUInt32LE(4), 2);
  const end = 20 + bytes.readUInt32LE(12);
  const doc = JSON.parse(bytes.toString("utf8", 20, end));
  assert.equal(bytes.toString("ascii", end + 4, end + 7), "BIN");
  function read(id) {
    const a = doc.accessors[id], b = doc.bufferViews[a.bufferView];
    const n = { SCALAR: 1, VEC2: 2, VEC3: 3, VEC4: 4, MAT4: 16 }[a.type];
    const w = { 5126: 4, 5123: 2, 5125: 4 }[a.componentType];
    assert(n && w && !a.sparse && !a.normalized && !b.byteStride && b.buffer === 0);
    assert((a.byteOffset ?? 0) + a.count*n*w <= b.byteLength);
    const start = end + 8 + (b.byteOffset ?? 0) + (a.byteOffset ?? 0);
    const get = offset => a.componentType === 5126 ? bytes.readFloatLE(offset) : bytes.readUIntLE(offset, w);
    return Array.from({length:a.count}, (_,i) => Array.from({length:n}, (_,j) => get(start + (i*n+j)*w)));
  }
  return {doc, read};
}

function analyzeMesh(p, uv, indices) {
  // Count components by indices first. Then virtually join equal positions on a 1 µm grid.
  const parent = p.map((_,i) => i), edges = new Map();
  function root(i) {
    while (parent[i] !== i) i = parent[i] = parent[parent[i]];
    return i;
  }
  const union = (i,j) => { parent[root(i)] = root(j); };
  const count = () => new Set(indices.map(root)).size;
  let area = 0, collapsedUV = 0;
  for (let t=0; t<indices.length; t+=3) {
    const [a,b,c] = indices.slice(t,t+3);
    for (const [i,j] of [[a,b],[b,c],[c,a]]) {
      union(i,j);
      const key = Math.min(i,j)*p.length + Math.max(i,j);
      if (!edges.has(key)) edges.set(key, [i,j,distance(p,i,j)]);
    }
    const [[u,v],[x,y],[r,s]] = [uv[a],uv[b],uv[c]];
    const triangle = Math.abs((x-u)*(s-v)-(r-u)*(y-v))/2;
    area += triangle;
    if (triangle < 1e-12) collapsedUV++;
  }
  const byIndex = count(), cells = new Map();
  for (const i of new Set(indices)) {
    const key = p[i].map(x => Math.round(x*1e6)).join(",");
    if (cells.has(key)) union(i, cells.get(key));
    else cells.set(key, i);
  }
  const data = {
    vertices:p.length, triangles:indices.length/3, byIndex, byPositionGrid:count(),
    uvOutsideUnitSquare:uv.filter(v => v.some(x => x < 0 || x > 1)).length,
    summedAbsUVArea:round(area), collapsedUV,
  };
  return { data, island:p.map((_,i)=>root(i)), edges:[...edges.values()].filter(([, , d]) => d >= 0.001) };
}

// Locate specific plates by their rest-space bounds from Figure::technician (mm).
// Do not generalize from a high stretch value on a flexible elbow to a hard part.
function hardParts(p, island, edges) {
  const bounds = new Map();
  p.forEach((v,i) => {
    const id = island[i];
    if (!bounds.has(id)) bounds.set(id, [v.slice(),v.slice()]);
    const [lo,hi] = bounds.get(id);
    v.forEach((x,k) => { lo[k]=Math.min(lo[k],x); hi[k]=Math.max(hi[k],x); });
  });
  function match(center, size) {
    const hits = [...bounds].filter(([, [lo,hi]]) => center.every((x,k) =>
      Math.abs(500*(hi[k]+lo[k])-x)<0.1 && Math.abs(1000*(hi[k]-lo[k])-size[k])<0.1));
    assert.equal(hits.length,1,"Expected exactly one technician plate");
    const edgeIds = edges.flatMap(([i],e) => island[i]===hits[0][0] ? [e] : []);
    assert(edgeIds.length);
    return edgeIds;
  }
  return {
    leftKneePlate:match([99,526,98],[99,81,24]),
    leftForearmGlass:match([617,1431,0],[77,9,64]),
    beltBuckle:match([0,996,116],[91,54,28]),
  };
}

// glTF column-major transforms. These fixtures have no scale or rest rotation.
function local([a,b,c], q=[0,0,0,1]) {
  const n = Math.hypot(...q), [x,y,z,w] = q.map(v => v/n);
  return [
    1-2*(y*y+z*z), 2*(x*y+z*w), 2*(x*z-y*w), 0,
    2*(x*y-z*w), 1-2*(x*x+z*z), 2*(y*z+x*w), 0,
    2*(x*z+y*w), 2*(y*z-x*w), 1-2*(x*x+y*y), 0,
    a,b,c,1
  ];
}
function mul(a,b) {
  return b.map((_,k) => {
    const i=k%4, j=k-i;
    return a[i]*b[j]+a[i+4]*b[j+1]+a[i+8]*b[j+2]+a[i+12]*b[j+3];
  });
}

function inspect(name) {
  const bytes = readFileSync(join(dir, name+".glb"));
  const {doc,read} = fixture(bytes);
  const {nodes,skins,meshes} = doc;
  assert(nodes[0].mesh === 0 && nodes[0].skin === 0 && !nodes[0].translation);
  assert(meshes.length === 1 && meshes[0].primitives.length === 1 && skins.length === 1);
  const prim = meshes[0].primitives[0], attr = prim.attributes;
  assert((prim.mode ?? 4) === 4 && !prim.targets && attr.WEIGHTS_1 == null);
  const p = read(attr.POSITION), weights = read(attr.WEIGHTS_0), joints = read(attr.JOINTS_0);
  const {data,edges,island} = analyzeMesh(p,read(attr.TEXCOORD_0),read(prim.indices).flat());
  const parts = name === "humanoid" ? hardParts(p,island,edges) : {};
  const parents = [], skin = skins[0], inv = read(skin.inverseBindMatrices);
  nodes.forEach((node,i) => {
    assert(!node.scale && !node.matrix && !node.rotation);
    for (const j of node.children ?? []) {
      assert(i < j && parents[j] == null && j !== 0);
      parents[j] = i;
    }
  });
  function pose(tracks, frame) {
    const translations = nodes.map(n => n.translation ?? [0,0,0]), rotations = [];
    for (const {target, values} of tracks) {
      (target.path === "rotation" ? rotations : translations)[target.node] = values[frame];
    }
    const world = [];
    nodes.forEach((_,i) => {
      const m = local(translations[i],rotations[i]);
      world[i] = parents[i] == null ? m : mul(world[parents[i]],m);
    });
    const palette = skin.joints.map((id,i) => mul(world[id],inv[i]));
    return p.map(([x,y,z],i) => {
      const v = [0,0,0];
      weights[i].forEach((w,j) => {
        if (!w) return;
        const m = palette[joints[i][j]];
        for (let k=0; k<3; k++) v[k] += w*(m[k]*x+m[k+4]*y+m[k+8]*z+m[k+12]);
      });
      return v;
    });
  }
  const rest = pose([],0);
  const restError = Math.max(...rest.map((v,i) => distance([v,p[i]],0,1)));
  const sumError = Math.max(...weights.map(w => Math.abs(w.reduce((a,b)=>a+b,0)-1)));
  assert(restError < 1e-5 && sumError < 1e-5 && edges.length);
  const clips = doc.animations.map(clip => {
    const input = clip.samplers[0].input, frames = read(input).length;
    const tracks = clip.channels.map(({sampler,target}) => {
      const s = clip.samplers[sampler], values = read(s.output);
      assert(s.input === input && values.length === frames && target.node > 0);
      assert(["rotation","translation"].includes(target.path));
      return {target,values};
    });
    const peaks = edges.map(()=>0);
    for (let f=0; f<frames; f++) {
      const v = pose(tracks,f);
      edges.forEach(([i,j,d],e) => {
        peaks[e] = Math.max(peaks[e],Math.abs(distance(v,i,j)/d-1));
      });
    }
    const partsMeasured = {};
    for (const [id,ids] of Object.entries(parts)) {
      partsMeasured[id] = {
        edgeCount:ids.length,
        maxChangePct:round(100*Math.max(...ids.map(i=>peaks[i]))),
        maxChangeMm:round(1000*Math.max(...ids.map(i=>peaks[i]*edges[i][2]))),
      };
    }
    peaks.sort((a,b)=>a-b);
    assert(Number.isFinite(peaks.at(-1)));
    return {
      name:clip.name, frames, channels:tracks.length,
      peakEdgeChangeP95Pct:round(100*peaks[Math.ceil(peaks.length*.95)-1]),
      peakEdgeChangeMaxPct:round(100*peaks.at(-1)),
      edgesOver20Pct:peaks.filter(x => x>.2).length,
      ...(name === "humanoid" ? {partsMeasured} : {}),
    };
  });
  return {
    name, sha256:createHash("sha256").update(bytes).digest("hex"), bytes:bytes.length,
    ...data, bones:skin.joints.length, maxRestErrorMm:round(1000*restError),
    maxWeightSumError:sumError, verticesWithTwoWeightsOver5Pct:weights.filter(w=>w.filter(x=>x>.05).length>=2).length,
    indexedEdgesAtLeast1mm:edges.length, clips,
  };
}
console.log(JSON.stringify(["humanoid","quadruped","vehicle"].map(inspect),null,2));

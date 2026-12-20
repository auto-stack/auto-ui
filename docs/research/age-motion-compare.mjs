// Read-only motion regression for AGE's rigged figures and GDQuest Mannequiny.
// node docs/research/age-motion-compare.mjs source.glb optimized.glb clip [limit_mm]
// One skinned node in the default scene, matching primitive and vertex order.
// Dense uncompressed GLB 2.0, float TRS, LINEAR/STEP, four influences, no morphs.
// Measure positions in metres at source keys and midpoints, without loop wrapping.
// This is a sampled check. It does not bound the continuous error between samples.
import assert from "node:assert/strict";
import { createHash } from "node:crypto";
import { readFileSync } from "node:fs";
import { pathToFileURL } from "node:url";

function decode(bytes) {
  assert(bytes.toString("ascii", 0, 4) === "glTF" && bytes.readUInt32LE(4) === 2 &&
    bytes.readUInt32LE(8) === bytes.length && bytes.toString("ascii", 16, 20) === "JSON",
    "Expected a GLB 2.0 container");
  const end = 20 + bytes.readUInt32LE(12);
  const doc = JSON.parse(bytes.toString("utf8", 20, end));
  const bin = bytes.subarray(end + 8);
  assert(bytes.readUInt32LE(end + 4) === 0x004e4942 && bytes.readUInt32LE(end) === bin.length &&
    doc.buffers.length === 1 && !doc.buffers[0].uri && doc.buffers[0].byteLength <= bin.length,
    "Expected one embedded BIN chunk");

  const cache = new Map();
  function read(id, type, kind = "float") {
    const a = doc.accessors[id], view = doc.bufferViews[a?.bufferView];
    assert(view?.buffer === 0 && !a.sparse && a.type === type && a.count > 0,
      `Expected dense ${type} at accessor ${id}`);
    const n = { SCALAR: 1, VEC3: 3, VEC4: 4, MAT4: 16 }[type];
    const width = { 5121: 1, 5123: 2, 5126: 4 }[a.componentType];
    const integer = width === 1 || width === 2;
    assert(kind === "joints" ? integer && !a.normalized :
      (width === 4 && !a.normalized) || (kind === "weights" && integer && a.normalized),
      `Unsupported ${kind} representation at accessor ${id}`);
    if (cache.has(id)) return cache.get(id);
    const size = n * width, stride = view.byteStride ?? size;
    const offset = view.byteOffset ?? 0, start = offset + (a.byteOffset ?? 0);
    assert(stride >= size && start >= offset && offset >= 0 &&
      start + (a.count - 1) * stride + size <= offset + view.byteLength &&
      offset + view.byteLength <= doc.buffers[0].byteLength, `Invalid bounds at accessor ${id}`);
    const divisor = a.normalized ? 2 ** (width * 8) - 1 : 1;
    const rows = Array.from({ length: a.count }, (_, i) =>
      Array.from({ length: n }, (_, j) => {
        const at = start + i * stride + j * width;
        return integer ? bin.readUIntLE(at, width) / divisor : bin.readFloatLE(at);
      }));
    assert(rows.every(row => row.every(Number.isFinite)), `Non-finite accessor ${id}`);
    cache.set(id, rows);
    return rows;
  }
  return { doc, read };
}

function unit(q) {
  const norm = Math.hypot(...q);
  assert(norm > 0 && Number.isFinite(norm), "Invalid rotation");
  return q.map(x => x / norm);
}

function slerp(a, b, u) {
  const dot = a.reduce((s, x, k) => s + x * b[k], 0);
  const sign = dot < 0 ? -1 : 1;
  const theta = Math.acos(Math.min(1, Math.abs(dot)));
  const weight = t => theta < 1e-7 ? t : Math.sin(t * theta) / Math.sin(theta);
  const left = weight(1 - u), right = sign * weight(u);
  return unit(a.map((x, k) => x * left + b[k] * right));
}

function sample({ times, values, mode, path }, t) {
  if (t <= times[0]) return values[0];
  if (t >= times.at(-1)) return values.at(-1);
  let lo = 0, hi = times.length - 1;
  while (lo + 1 < hi) {
    const mid = (lo + hi) >>> 1;
    if (times[mid] <= t) lo = mid;
    else hi = mid;
  }
  if (mode === "STEP" || t === times[lo]) return values[lo];
  const u = (t - times[lo]) / (times[hi] - times[lo]);
  const a = values[lo], b = values[hi];
  return path === "rotation" ? slerp(a, b, u) : a.map((x, k) => x + u * (b[k] - x));
}

// Column-major T * R * S. Static matrix nodes may parent animated TRS nodes.
function local({ matrix, translation = [0, 0, 0], rotation = [0, 0, 0, 1], scale = [1, 1, 1] }) {
  if (matrix) return matrix;
  const [x, y, z, w] = unit(rotation), [a, b, c] = scale;
  return [
    a*(1-2*(y*y+z*z)), a*2*(x*y+z*w), a*2*(x*z-y*w), 0,
    b*2*(x*y-z*w), b*(1-2*(x*x+z*z)), b*2*(y*z+x*w), 0,
    c*2*(x*z+y*w), c*2*(y*z-x*w), c*(1-2*(x*x+y*y)), 0,
    ...translation, 1,
  ];
}

function multiply(a, b) {
  return b.map((_, k) => {
    const i = k % 4, j = k - i;
    return a[i]*b[j] + a[i+4]*b[j+1] + a[i+8]*b[j+2] + a[i+12]*b[j+3];
  });
}

export function load(file, clipName) {
  const bytes = readFileSync(file);
  const { doc, read } = decode(bytes);
  const { nodes } = doc;
  const parents = new Map();
  const queue = doc.scenes[doc.scene ?? 0].nodes.map(i => [i, null]);
  for (const [i, parent] of queue) {
    assert(nodes[i] && !parents.has(i), "Invalid or repeated node in scene");
    parents.set(i, parent);
    for (const child of nodes[i].children ?? []) queue.push([child, i]);
  }
  const meshNodes = [...parents.keys()].filter(i => nodes[i].mesh != null);
  assert(meshNodes.length === 1 && nodes[meshNodes[0]].skin != null, "Expected one skinned mesh node");
  const node = nodes[meshNodes[0]], skin = doc.skins[node.skin];
  const joints = skin.joints;
  assert(joints.length && joints.every(j => parents.has(j)), "Skin references absent nodes");
  const inverse = skin.inverseBindMatrices == null ? joints.map(() => local({})) :
    read(skin.inverseBindMatrices, "MAT4");
  assert(inverse.length === joints.length, "Bind count mismatch");

  const parts = doc.meshes[node.mesh].primitives.map(({ attributes: a, targets, extensions }) => {
    assert(!targets?.length && !extensions?.KHR_draco_mesh_compression &&
      a.WEIGHTS_1 == null && a.JOINTS_1 == null, "Only four-influence uncompressed meshes are supported");
    const p = read(a.POSITION, "VEC3");
    const ids = read(a.JOINTS_0, "VEC4", "joints");
    const weights = read(a.WEIGHTS_0, "VEC4", "weights").map(row => {
      const sum = row.reduce((x, y) => x + y, 0);
      assert(sum > 0 && row.every(x => x >= 0), "Invalid skin weights");
      return row.map(x => x / sum);
    });
    assert(p.length === ids.length && p.length === weights.length &&
      ids.every(row => row.every(i => i < joints.length)), "Invalid vertex or joint count");
    return { p, ids, weights, xyz: new Float64Array(p.length * 3) };
  });
  assert(parts.length, "No skinned geometry");

  const clips = (doc.animations ?? []).filter(a => a.name === clipName);
  assert(clips.length === 1, `Expected exactly one clip "${clipName}" in ${file}`);
  const [clip] = clips, seen = new Set(), keyTimes = new Set();
  const tracks = clip.channels.map(({ sampler, target: { node, path } }) => {
    const key = node + "/" + path;
    assert(parents.has(node) && !nodes[node].matrix && !seen.has(key) &&
      ["translation", "rotation", "scale"].includes(path), `Invalid TRS target ${key}`);
    seen.add(key);
    const { input, output, interpolation: mode = "LINEAR" } = clip.samplers[sampler];
    assert(["LINEAR", "STEP"].includes(mode), `Unsupported interpolation ${mode}`);
    const times = read(input, "SCALAR").flat();
    const raw = read(output, path === "rotation" ? "VEC4" : "VEC3");
    assert(raw.length === times.length && times.every((t, i) => t >= 0 && (!i || t > times[i-1])),
      `Invalid key times for ${key}`);
    times.forEach(t => keyTimes.add(t));
    return { node, path, times, mode, values: path === "rotation" ? raw.map(unit) : raw };
  });
  assert(keyTimes.size, "No animation keys");
  const times = [...keyTimes].sort((a, b) => a - b);
  const info = {
    file, sha256: createHash("sha256").update(bytes).digest("hex"), bytes: bytes.length,
    joints: joints.length, channels: tracks.length, keys: tracks.reduce((n, t) => n + t.times.length, 0),
    first_key_s: times[0], duration_s: times.at(-1),
  };

  function evaluate(t) {
    const pose = nodes.map(n => ({ ...n }));
    for (const track of tracks) pose[track.node][track.path] = sample(track, t);
    const worlds = [];
    for (const [i, parent] of parents) {
      const matrix = local(pose[i]);
      worlds[i] = parent == null ? matrix : multiply(worlds[parent], matrix);
    }
    // In world space the mesh transform cancels its inverse in the joint palette.
    const palette = joints.map((j, i) => multiply(worlds[j], inverse[i]));
    for (const { p, ids, weights, xyz } of parts) {
      xyz.fill(0);
      for (let i = 0; i < p.length; ++i) {
        const [x, y, z] = p[i];
        for (let k = 0; k < 4; ++k) {
          const w = weights[i][k];
          if (!w) continue;
          const m = palette[ids[i][k]];
          for (let r = 0; r < 3; ++r)
            xyz[i*3+r] += w * (m[r]*x + m[r+4]*y + m[r+8]*z + m[r+12]);
        }
      }
    }
  }
  return { times, info, parts, evaluate };
}

function compare(args) {
  const [source, optimized, clip, limit = "1"] = args;
  const threshold_mm = Number(limit);
  assert(source && optimized && clip && args.length <= 4 && Number.isFinite(threshold_mm) && threshold_mm >= 0,
    "Usage: node age-motion-compare.mjs source.glb optimized.glb clip [limit_mm]");
  const a = load(source, clip), b = load(optimized, clip);
  const counts = model => model.parts.map(p => p.p.length);
  assert.deepEqual(counts(a), counts(b), "Expected matching per-primitive vertex counts");
  // Union across all source channels, with each key and midpoint weighted equally.
  const times = a.times.flatMap((t, i, all) => i ? [(all[i-1]+t)/2, t] : [t]);
  let total = 0, peak = 0, samples = 0, worst = null;
  const bounds = { min:[Infinity,Infinity,Infinity], max:[-Infinity,-Infinity,-Infinity] };
  for (const t of times) {
    a.evaluate(t);
    b.evaluate(t);
    for (let p = 0; p < a.parts.length; ++p) {
      const x = a.parts[p].xyz, y = b.parts[p].xyz;
      for (let i = 0; i < x.length; i += 3) {
        for (let k=0;k<3;k++) {
          bounds.min[k]=Math.min(bounds.min[k],y[i+k]);
          bounds.max[k]=Math.max(bounds.max[k],y[i+k]);
        }
        const mm = 1000 * Math.hypot(x[i]-y[i], x[i+1]-y[i+1], x[i+2]-y[i+2]);
        if (mm > peak) {
          peak = mm;
          worst = { time_s: t, primitive: p, vertex: i/3 };
        }
        total += mm;
        ++samples;
      }
    }
  }
  assert(samples && Number.isFinite(total), "No samples or invalid transformed positions");
  const duration_error_s = Math.abs(a.info.duration_s - b.info.duration_s);
  return {
    passed: peak <= threshold_mm && duration_error_s <= 1e-6,
    clip, source: a.info, optimized: b.info, threshold_mm, duration_error_s, optimized_bounds_m:bounds,
    vertices: samples / times.length, source_key_times: a.times.length, sampled_times: times.length,
    vertex_samples: samples, max_error_mm: peak, mean_error_mm: total / samples, worst,
  };
}

if (process.argv[1] && pathToFileURL(process.argv[1]).href === import.meta.url) try {
  const report = compare(process.argv.slice(2));
  console.log(JSON.stringify(report, null, 2));
  if (!report.passed) process.exitCode = 1;
} catch (err) {
  console.log(JSON.stringify({ passed: false, error: err.message }));
  process.exitCode = 2;
}

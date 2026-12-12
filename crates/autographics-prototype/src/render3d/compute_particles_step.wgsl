struct ComputeParticle {
    pos_phase: vec4<f32>,
    vel_size: vec4<f32>,
};

struct ComputeSimUniform {
    vp: mat4x4<f32>,
    cam_right_pad: vec4<f32>,
    cam_up_pad: vec4<f32>,
    center_spread: vec4<f32>,
    sim_params: vec4<f32>,     // x=count, y=time, z=dt, w=speed
    style_params: vec4<f32>,   // x=particle_size, y=curl_strength, z=soft_depth_range, w=seed
    camera_params: vec4<f32>,  // x=near, y=far, z=is_ortho, w=mode(0=points,1=soft_quads)
    color_a: vec4<f32>,
    color_b: vec4<f32>,
    screen_params: vec4<f32>,  // x=width, y=height, z=alpha, w=playing
};

@group(0) @binding(0) var<uniform> sim: ComputeSimUniform;
@group(0) @binding(1) var<storage, read_write> particles: array<ComputeParticle>;

fn hash_u32(v: u32) -> u32 {
    var x = v;
    x = x ^ (x >> 16u);
    x = x * 0x7feb352du;
    x = x ^ (x >> 15u);
    x = x * 0x846ca68bu;
    x = x ^ (x >> 16u);
    return x;
}

fn rand01(idx: u32, channel: u32, seed: u32) -> f32 {
    let h = hash_u32(idx * 1664525u + channel * 1013904223u + seed * 374761393u);
    return f32(h & 0x00ffffffu) / 16777216.0;
}

fn curl_field(p: vec3<f32>, t: f32, curl: f32) -> vec3<f32> {
    let f1 = sin(p.y * 0.85 + t * 0.9) * cos(p.z * 0.75 - t * 0.6);
    let f2 = sin(p.z * 0.80 - t * 0.7) * cos(p.x * 0.90 + t * 0.8);
    let f3 = sin(p.x * 0.70 + t * 0.65) * cos(p.y * 0.85 - t * 0.75);
    return vec3<f32>(f1, f2, f3) * curl;
}

@compute @workgroup_size(64)
fn cs_init(@builtin(global_invocation_id) gid: vec3<u32>) {
    let idx = gid.x;
    let count = u32(sim.sim_params.x);
    if idx >= count {
        return;
    }
    let seed = u32(max(sim.style_params.w, 0.0));
    let u = rand01(idx, 0u, seed);
    let v = rand01(idx, 1u, seed);
    let w = rand01(idx, 2u, seed);
    let spread = max(sim.center_spread.w, 0.1);

    var pos: vec3<f32>;
    var vel: vec3<f32>;
    if sim.camera_params.w > 0.5 {
        // soft_quads: volumetric puff cloud positioned over geometry
        let theta = u * 6.2831853;
        let rad = sqrt(v) * spread * 0.55;
        let h = (w - 0.35) * spread * 0.45;
        pos = sim.center_spread.xyz + vec3<f32>(cos(theta) * rad, h, sin(theta) * rad);
        vel = vec3<f32>(-sin(theta) * 0.25, 0.45 + w * 0.45, cos(theta) * 0.25);
    } else {
        // points: spiral galaxy / vortex torus distribution
        let theta = u * 6.2831853 + v * 3.1415926;
        let rad = (0.18 + 0.82 * pow(v, 0.65)) * spread;
        let thickness = (w - 0.5) * spread * 0.22;
        pos = sim.center_spread.xyz + vec3<f32>(cos(theta) * rad, thickness, sin(theta) * rad);
        vel = vec3<f32>(-sin(theta), (w - 0.5) * 0.5, cos(theta)) * (1.2 / max(rad * 0.35, 0.4));
    }
    let phase = rand01(idx, 3u, seed);
    let size = sim.style_params.x * (0.75 + 0.5 * rand01(idx, 4u, seed));
    particles[idx].pos_phase = vec4<f32>(pos, phase);
    particles[idx].vel_size = vec4<f32>(vel, size);
}

@compute @workgroup_size(64)
fn cs_step(@builtin(global_invocation_id) gid: vec3<u32>) {
    let idx = gid.x;
    let count = u32(sim.sim_params.x);
    if idx >= count || sim.screen_params.w < 0.5 {
        return;
    }
    let dt = clamp(sim.sim_params.z, 0.0, 0.05) * sim.sim_params.w;
    if dt <= 0.0 {
        return;
    }
    let t = sim.sim_params.y;
    let center = sim.center_spread.xyz;
    let spread = max(sim.center_spread.w, 0.1);
    let curl = sim.style_params.y;

    var p = particles[idx].pos_phase.xyz;
    var phase = particles[idx].pos_phase.w;
    var v = particles[idx].vel_size.xyz;
    let size = particles[idx].vel_size.w;

    let rel = p - center;
    let dist = max(length(rel), 0.05);
    let tangent = vec3<f32>(-rel.z, 0.0, rel.x) / dist;
    let pull = -rel * 0.35;
    let swirl = curl_field(rel * 0.45, t, curl);

    v = v * 0.96 + (tangent * 1.35 + pull + swirl) * dt;
    p = p + v * dt;
    phase = fract(phase + dt * 0.35);

    if length(p - center) > spread * 1.45 {
        let seed = u32(max(sim.style_params.w, 0.0)) + u32(t * 60.0);
        let a = rand01(idx, 0u, seed) * 6.2831853;
        let r = sqrt(rand01(idx, 1u, seed)) * spread * 0.45;
        p = center + vec3<f32>(cos(a) * r, (rand01(idx, 2u, seed) - 0.5) * spread * 0.25, sin(a) * r);
        v = vec3<f32>(-sin(a), 0.35, cos(a)) * 0.6;
    }

    particles[idx].pos_phase = vec4<f32>(p, phase);
    particles[idx].vel_size = vec4<f32>(v, size);
}

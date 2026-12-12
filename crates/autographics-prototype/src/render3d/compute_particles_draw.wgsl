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
@group(0) @binding(1) var<storage, read> particles: array<ComputeParticle>;
@group(0) @binding(2) var scene_depth: texture_depth_2d;

struct VertexOut {
    @builtin(position) clip: vec4<f32>,
    @location(0) local_uv: vec2<f32>,
    @location(1) color: vec4<f32>,
};

@vertex
fn vs_main(
    @builtin(vertex_index) vi: u32,
    @builtin(instance_index) ii: u32,
) -> VertexOut {
    let corners = array<vec2<f32>, 6>(
        vec2<f32>(-1.0, -1.0),
        vec2<f32>(1.0, -1.0),
        vec2<f32>(1.0, 1.0),
        vec2<f32>(-1.0, -1.0),
        vec2<f32>(1.0, 1.0),
        vec2<f32>(-1.0, 1.0),
    );
    let corner = corners[vi % 6u];
    let p = particles[ii];
    let size = p.vel_size.w;
    let world = p.pos_phase.xyz
        + (sim.cam_right_pad.xyz * corner.x + sim.cam_up_pad.xyz * corner.y) * size;
    let phase = p.pos_phase.w;
    let rgb = mix(sim.color_a.rgb, sim.color_b.rgb, phase);

    var out: VertexOut;
    out.clip = sim.vp * vec4<f32>(world, 1.0);
    out.local_uv = corner;
    out.color = vec4<f32>(rgb, sim.screen_params.z);
    return out;
}

fn linear_depth(ndc_z: f32) -> f32 {
    let near = max(sim.camera_params.x, 0.001);
    let far = max(sim.camera_params.y, near + 0.1);
    if sim.camera_params.z > 0.5 {
        return near + ndc_z * (far - near);
    }
    let denom = max(far - ndc_z * (far - near), 0.0001);
    return (near * far) / denom;
}

@fragment
fn fs_main(in: VertexOut) -> @location(0) vec4<f32> {
    let r2 = dot(in.local_uv, in.local_uv);
    if r2 > 1.0 {
        discard;
    }
    let radial = 1.0 - r2;
    let falloff = select(radial * radial, smoothstep(1.0, 0.0, sqrt(r2)), sim.camera_params.w > 0.5);

    var soft_fade = 1.0;
    let soft_range = sim.style_params.z;
    if soft_range > 0.0001 {
        let max_x = max(i32(sim.screen_params.x) - 1, 0);
        let max_y = max(i32(sim.screen_params.y) - 1, 0);
        let pix = clamp(vec2<i32>(in.clip.xy), vec2<i32>(0, 0), vec2<i32>(max_x, max_y));
        let scene_ndc = textureLoad(scene_depth, pix, 0);
        let scene_z = linear_depth(scene_ndc);
        let frag_z = linear_depth(in.clip.z);
        soft_fade = clamp((scene_z - frag_z) / soft_range, 0.0, 1.0);
    }

    let alpha = in.color.a * falloff * soft_fade;
    if alpha <= 0.002 {
        discard;
    }
    return vec4<f32>(in.color.rgb, alpha);
}

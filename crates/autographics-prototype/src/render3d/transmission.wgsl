struct TransmissionUniform {
    model: mat4x4<f32>,
    vp: mat4x4<f32>,
    eye_screen: vec4<f32>,           // xyz = eye_pos, w = screen_width
    params: vec4<f32>,               // x = ior, y = transmission, z = thickness, w = roughness
    color_dispersion: vec4<f32>,     // rgb = tint, w = dispersion
    attenuation_screenh: vec4<f32>,  // rgb = attenuation_color, w = screen_height
    light_dir_energy: vec4<f32>,     // xyz = light_dir, w = energy
};

@group(0) @binding(0) var<uniform> tr: TransmissionUniform;
@group(0) @binding(1) var scene_bg: texture_2d<f32>;
@group(0) @binding(2) var bg_sampler: sampler;

struct VertexInUv {
    @location(0) position: vec3<f32>,
    @location(1) normal: vec3<f32>,
    @location(2) color: vec4<f32>,
    @location(3) uv: vec2<f32>,
};

struct VertexInPlain {
    @location(0) position: vec3<f32>,
    @location(1) normal: vec3<f32>,
    @location(2) color: vec4<f32>,
};

struct VertexOut {
    @builtin(position) clip: vec4<f32>,
    @location(0) world_pos: vec3<f32>,
    @location(1) normal: vec3<f32>,
    @location(2) uv: vec2<f32>,
};

fn safe_norm(v: vec3<f32>) -> vec3<f32> {
    let l2 = dot(v, v);
    if l2 > 1e-8 {
        return v * inverseSqrt(l2);
    }
    return vec3<f32>(0.0, 1.0, 0.0);
}

fn eval_vertex(pos: vec3<f32>, normal: vec3<f32>, uv: vec2<f32>) -> VertexOut {
    let world = tr.model * vec4<f32>(pos, 1.0);
    var out: VertexOut;
    out.clip = tr.vp * world;
    out.world_pos = world.xyz;
    out.normal = safe_norm((tr.model * vec4<f32>(normal, 0.0)).xyz);
    out.uv = uv;
    return out;
}

@vertex
fn vs_uv(in: VertexInUv) -> VertexOut {
    return eval_vertex(in.position, in.normal, in.uv);
}

@vertex
fn vs_plain(in: VertexInPlain) -> VertexOut {
    return eval_vertex(in.position, in.normal, in.position.xz * 0.5 + vec2<f32>(0.5));
}

@fragment
fn fs_main(in: VertexOut) -> @location(0) vec4<f32> {
    let n = safe_norm(in.normal);
    let v = safe_norm(tr.eye_screen.xyz - in.world_pos);
    let l = safe_norm(tr.light_dir_energy.xyz);
    let h = safe_norm(v + l);

    let ndv = clamp(abs(dot(n, v)), 0.0, 1.0);
    let ior = clamp(tr.params.x, 1.0, 2.5);
    let transmission = clamp(tr.params.y, 0.0, 1.0);
    let thickness = max(tr.params.z, 0.0);
    let roughness = clamp(tr.params.w, 0.0, 1.0);
    let dispersion = max(tr.color_dispersion.w, 0.0);

    let r0 = pow((1.0 - ior) / (1.0 + ior), 2.0);
    let fresnel = r0 + (1.0 - r0) * pow(1.0 - ndv, 4.5);

    let screen_size = max(vec2<f32>(tr.eye_screen.w, tr.attenuation_screenh.w), vec2<f32>(1.0));
    let base_uv = clamp(in.clip.xy / screen_size, vec2<f32>(0.002), vec2<f32>(0.998));

    let view_n_offset = (tr.vp * vec4<f32>(n, 0.0)).xy;
    let refr_scale = (ior - 1.0) * (0.045 + 0.035 * thickness) * transmission;
    let offset = view_n_offset * refr_scale;

    let blur = roughness * 0.018;
    let uv_r = clamp(base_uv - offset * (1.0 - dispersion * 0.14), vec2<f32>(0.002), vec2<f32>(0.998));
    let uv_g = clamp(base_uv - offset, vec2<f32>(0.002), vec2<f32>(0.998));
    let uv_b = clamp(base_uv - offset * (1.0 + dispersion * 0.14), vec2<f32>(0.002), vec2<f32>(0.998));

    var r_col = textureSampleLevel(scene_bg, bg_sampler, uv_r, 0.0).r;
    var g_col = textureSampleLevel(scene_bg, bg_sampler, uv_g, 0.0).g;
    var b_col = textureSampleLevel(scene_bg, bg_sampler, uv_b, 0.0).b;
    if blur > 0.0005 {
        let tap = vec2<f32>(blur, blur * 0.75);
        r_col = 0.5 * r_col
            + 0.25 * textureSampleLevel(scene_bg, bg_sampler, clamp(uv_r + tap, vec2<f32>(0.002), vec2<f32>(0.998)), 0.0).r
            + 0.25 * textureSampleLevel(scene_bg, bg_sampler, clamp(uv_r - tap, vec2<f32>(0.002), vec2<f32>(0.998)), 0.0).r;
        g_col = 0.5 * g_col
            + 0.25 * textureSampleLevel(scene_bg, bg_sampler, clamp(uv_g + tap, vec2<f32>(0.002), vec2<f32>(0.998)), 0.0).g
            + 0.25 * textureSampleLevel(scene_bg, bg_sampler, clamp(uv_g - tap, vec2<f32>(0.002), vec2<f32>(0.998)), 0.0).g;
        b_col = 0.5 * b_col
            + 0.25 * textureSampleLevel(scene_bg, bg_sampler, clamp(uv_b + tap, vec2<f32>(0.002), vec2<f32>(0.998)), 0.0).b
            + 0.25 * textureSampleLevel(scene_bg, bg_sampler, clamp(uv_b - tap, vec2<f32>(0.002), vec2<f32>(0.998)), 0.0).b;
    }
    let refracted = vec3<f32>(r_col, g_col, b_col);

    let sigma = max(-log(clamp(tr.attenuation_screenh.rgb, vec3<f32>(0.02), vec3<f32>(1.0))), vec3<f32>(0.0));
    let absorb = exp(-sigma * thickness * (1.2 - 0.5 * ndv));

    let ndl = max(dot(n, l), 0.0);
    let shininess = mix(128.0, 12.0, roughness);
    let spec = pow(max(dot(n, h), 0.0), shininess) * tr.light_dir_energy.w * (0.4 + 0.8 * fresnel);
    let opaque_lit = tr.color_dispersion.rgb * (0.28 + 0.72 * ndl * tr.light_dir_energy.w);

    let transmitted = refracted * tr.color_dispersion.rgb * absorb;
    let body = mix(opaque_lit, transmitted, transmission);
    let rim_col = vec3<f32>(0.88, 0.95, 1.0) * fresnel * (0.55 + 0.45 * tr.light_dir_energy.w);
    let out_rgb = body + rim_col + vec3<f32>(spec);
    return vec4<f32>(out_rgb, 1.0);
}

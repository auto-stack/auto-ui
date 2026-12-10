struct PostFxUniform {
    params: vec4<f32>,       // x = mode (0=None,1=Linear,2=Reinhard,3=Aces,4=Agx), y = exposure, z = bloom_enabled, w = threshold
    bloom_params: vec4<f32>, // x = strength, y = radius, z = texel_x, w = texel_y
};

@group(0) @binding(0) var<uniform> pf: PostFxUniform;
@group(0) @binding(1) var src_tex: texture_2d<f32>;
@group(0) @binding(2) var bloom_tex: texture_2d<f32>;
@group(0) @binding(3) var pf_sampler: sampler;

struct FsOut {
    @builtin(position) clip: vec4<f32>,
    @location(0) uv: vec2<f32>,
};

@vertex
fn vs_fs(@builtin(vertex_index) vi: u32) -> FsOut {
    var pos = array<vec2<f32>, 3>(
        vec2<f32>(-1.0, -1.0),
        vec2<f32>(3.0, -1.0),
        vec2<f32>(-1.0, 3.0),
    );
    let xy = pos[vi];
    let uv = vec2<f32>(xy.x * 0.5 + 0.5, 0.5 - xy.y * 0.5);
    return FsOut(vec4<f32>(xy, 0.0, 1.0), uv);
}

@fragment
fn fs_prefilter(in: FsOut) -> @location(0) vec4<f32> {
    let ts = pf.bloom_params.zw;
    let c0 = textureSample(src_tex, pf_sampler, in.uv + vec2<f32>(-ts.x, -ts.y)).rgb;
    let c1 = textureSample(src_tex, pf_sampler, in.uv + vec2<f32>(ts.x, -ts.y)).rgb;
    let c2 = textureSample(src_tex, pf_sampler, in.uv + vec2<f32>(-ts.x, ts.y)).rgb;
    let c3 = textureSample(src_tex, pf_sampler, in.uv + vec2<f32>(ts.x, ts.y)).rgb;
    let c = max((c0 + c1 + c2 + c3) * 0.25, vec3<f32>(0.0));

    let threshold = max(pf.params.w, 0.0);
    let br = max(max(c.r, c.g), c.b);
    let knee = max(threshold * 0.5, 0.05);
    let soft = clamp(br - threshold + knee, 0.0, 2.0 * knee);
    let rq = (soft * soft) / (4.0 * knee);
    let contrib = max(rq, br - threshold) / max(br, 0.0001);
    return vec4<f32>(c * clamp(contrib, 0.0, 100.0), 1.0);
}

@fragment
fn fs_downsample(in: FsOut) -> @location(0) vec4<f32> {
    let ts = pf.bloom_params.zw;
    let a = textureSample(src_tex, pf_sampler, in.uv + vec2<f32>(-2.0 * ts.x, 2.0 * ts.y)).rgb;
    let b = textureSample(src_tex, pf_sampler, in.uv + vec2<f32>(0.0, 2.0 * ts.y)).rgb;
    let c = textureSample(src_tex, pf_sampler, in.uv + vec2<f32>(2.0 * ts.x, 2.0 * ts.y)).rgb;
    let d = textureSample(src_tex, pf_sampler, in.uv + vec2<f32>(-ts.x, ts.y)).rgb;
    let e = textureSample(src_tex, pf_sampler, in.uv + vec2<f32>(ts.x, ts.y)).rgb;
    let f = textureSample(src_tex, pf_sampler, in.uv + vec2<f32>(-2.0 * ts.x, 0.0)).rgb;
    let g = textureSample(src_tex, pf_sampler, in.uv).rgb;
    let h = textureSample(src_tex, pf_sampler, in.uv + vec2<f32>(2.0 * ts.x, 0.0)).rgb;
    let i = textureSample(src_tex, pf_sampler, in.uv + vec2<f32>(-ts.x, -ts.y)).rgb;
    let j = textureSample(src_tex, pf_sampler, in.uv + vec2<f32>(ts.x, -ts.y)).rgb;
    let k = textureSample(src_tex, pf_sampler, in.uv + vec2<f32>(-2.0 * ts.x, -2.0 * ts.y)).rgb;
    let l = textureSample(src_tex, pf_sampler, in.uv + vec2<f32>(0.0, -2.0 * ts.y)).rgb;
    let m = textureSample(src_tex, pf_sampler, in.uv + vec2<f32>(2.0 * ts.x, -2.0 * ts.y)).rgb;

    var down = g * 0.125;
    down += (a + c + k + m) * 0.03125;
    down += (b + f + h + l) * 0.0625;
    down += (d + e + i + j) * 0.125;
    return vec4<f32>(max(down, vec3<f32>(0.0)), 1.0);
}

@fragment
fn fs_upsample(in: FsOut) -> @location(0) vec4<f32> {
    let rad = max(pf.bloom_params.y, 0.1);
    let ts = pf.bloom_params.zw * rad;
    let a = textureSample(src_tex, pf_sampler, in.uv + vec2<f32>(-ts.x, ts.y)).rgb;
    let b = textureSample(src_tex, pf_sampler, in.uv + vec2<f32>(0.0, ts.y)).rgb * 2.0;
    let c = textureSample(src_tex, pf_sampler, in.uv + vec2<f32>(ts.x, ts.y)).rgb;
    let d = textureSample(src_tex, pf_sampler, in.uv + vec2<f32>(-ts.x, 0.0)).rgb * 2.0;
    let e = textureSample(src_tex, pf_sampler, in.uv).rgb * 4.0;
    let f = textureSample(src_tex, pf_sampler, in.uv + vec2<f32>(ts.x, 0.0)).rgb * 2.0;
    let g = textureSample(src_tex, pf_sampler, in.uv + vec2<f32>(-ts.x, -ts.y)).rgb;
    let h = textureSample(src_tex, pf_sampler, in.uv + vec2<f32>(0.0, -ts.y)).rgb * 2.0;
    let i = textureSample(src_tex, pf_sampler, in.uv + vec2<f32>(ts.x, -ts.y)).rgb;
    let up = (a + b + c + d + e + f + g + h + i) * (1.0 / 16.0);
    return vec4<f32>(up, 1.0);
}

fn tonemap_aces(x: vec3<f32>) -> vec3<f32> {
    let c = x * 0.6;
    let a = 2.51;
    let b = 0.03;
    let d = 2.43;
    let e = 0.14;
    let num = c * (a * c + vec3<f32>(b));
    let den = c * (d * c + vec3<f32>(0.59)) + vec3<f32>(e);
    return clamp(num / max(den, vec3<f32>(0.0001)), vec3<f32>(0.0), vec3<f32>(1.0));
}

fn agx_contrast_approx(x: vec3<f32>) -> vec3<f32> {
    let x2 = x * x;
    let x4 = x2 * x2;
    return 15.5 * x4 * x2 - 40.14 * x4 * x + 31.96 * x4 - 6.868 * x2 * x + 0.4298 * x2 + 0.1191 * x - 0.00232;
}

fn tonemap_agx(col_in: vec3<f32>) -> vec3<f32> {
    let agx_mat = mat3x3<f32>(
        vec3<f32>(0.84247906, 0.04232824, 0.04237565),
        vec3<f32>(0.07843360, 0.87846864, 0.07843360),
        vec3<f32>(0.07922375, 0.07916613, 0.87914297),
    );
    let agx_mat_inv = mat3x3<f32>(
        vec3<f32>(1.1968790, -0.05289685, -0.05297163),
        vec3<f32>(-0.09802088, 1.1519031, -0.09804345),
        vec3<f32>(-0.09902975, -0.09896118, 1.1510737),
    );
    let min_ev = -12.47393;
    let max_ev = 4.026069;
    var val = agx_mat * max(col_in, vec3<f32>(1e-6));
    val = clamp(log2(val), vec3<f32>(min_ev), vec3<f32>(max_ev));
    val = (val - vec3<f32>(min_ev)) / (max_ev - min_ev);
    val = agx_contrast_approx(val);
    val = agx_mat_inv * val;
    return clamp(val, vec3<f32>(0.0), vec3<f32>(1.0));
}

@fragment
fn fs_composite(in: FsOut) -> @location(0) vec4<f32> {
    var hdr = textureSample(src_tex, pf_sampler, in.uv).rgb;
    if pf.params.z > 0.5 {
        let bloom = textureSample(bloom_tex, pf_sampler, in.uv).rgb;
        hdr += bloom * pf.bloom_params.x * 0.25;
    }

    let mode = u32(pf.params.x + 0.5);
    let exposure = pf.params.y;
    var out_col = max(hdr, vec3<f32>(0.0));
    if mode == 0u {
        out_col = clamp(out_col, vec3<f32>(0.0), vec3<f32>(1.0));
    } else if mode == 1u {
        out_col = clamp(out_col * exposure, vec3<f32>(0.0), vec3<f32>(1.0));
    } else if mode == 2u {
        let e = out_col * exposure;
        out_col = e / (vec3<f32>(1.0) + e);
    } else if mode == 3u {
        out_col = tonemap_aces(out_col * exposure);
    } else if mode == 4u {
        out_col = tonemap_agx(out_col * exposure);
    }
    return vec4<f32>(out_col, 1.0);
}

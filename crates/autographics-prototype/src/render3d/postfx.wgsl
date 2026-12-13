struct PostFxUniform {
    params: vec4<f32>,         // x=mode(0..4), y=exposure, z=bloom_on, w=bloom_threshold
    bloom_params: vec4<f32>,   // x=strength, y=radius, z=texel_x, w=texel_y
    ssao_params: vec4<f32>,    // x=ssao_on, y=radius, z=intensity, w=hdr_width
    dof_params: vec4<f32>,     // x=dof_on, y=focus_dist, z=focus_range, w=bokeh_radius
    grade_params: vec4<f32>,   // x=agx_mix, y=contrast, z=saturation, w=vignette
    shadow_tint: vec4<f32>,    // xyz=tint, w=chromatic_aberration
    highlight_tint: vec4<f32>, // xyz=tint, w=ads_blur
    fx_params: vec4<f32>,      // x=damage_flash, y=fxaa_on, z=sharpen, w=film_grain
    misc_params: vec4<f32>,    // x=dither_on, y=time_sec, z=present_is_srgb, w=blur_dir_x
    blur_params: vec4<f32>,    // x=blur_dir_y, y=aspect, z=hdr_height, w=0.0
};

@group(0) @binding(0) var<uniform> pf: PostFxUniform;
@group(0) @binding(1) var src_tex: texture_2d<f32>;
@group(0) @binding(2) var bloom_tex: texture_2d<f32>;
@group(0) @binding(3) var pf_sampler: sampler;
@group(0) @binding(4) var scene_depth: texture_depth_2d;
@group(0) @binding(5) var ao_tex: texture_2d<f32>;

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

fn linear_depth_pf(ndc_z: f32) -> f32 {
    let near = 0.1;
    let far = 200.0;
    return (near * far) / max(far - ndc_z * (far - near), 0.0001);
}

fn ign(pixel: vec2<f32>) -> f32 {
    return fract(52.9829189 * fract(dot(pixel, vec2<f32>(0.06711056, 0.00583715))));
}

fn hash12(p: vec2<f32>) -> f32 {
    var p3 = fract(vec3<f32>(p.x, p.y, p.x) * 0.1031);
    p3 += dot(p3, p3.yzx + 33.33);
    return fract((p3.x + p3.y) * p3.z);
}

fn luma_709(c: vec3<f32>) -> f32 {
    return dot(c, vec3<f32>(0.2126, 0.7152, 0.0722));
}

fn luma_601(c: vec3<f32>) -> f32 {
    return dot(c, vec3<f32>(0.299, 0.587, 0.114));
}

fn linear_to_srgb(c: vec3<f32>) -> vec3<f32> {
    let clamped = clamp(c, vec3<f32>(0.0), vec3<f32>(1.0));
    let lo = clamped * 12.92;
    let hi = 1.055 * pow(max(clamped, vec3<f32>(0.0031308)), vec3<f32>(1.0 / 2.4)) - 0.055;
    return select(hi, lo, clamped <= vec3<f32>(0.0031308));
}

fn srgb_to_linear(c: vec3<f32>) -> vec3<f32> {
    let clamped = clamp(c, vec3<f32>(0.0), vec3<f32>(1.0));
    let lo = clamped / 12.92;
    let hi = pow((clamped + 0.055) / 1.055, vec3<f32>(2.4));
    return select(hi, lo, clamped <= vec3<f32>(0.04045));
}

@fragment
fn fs_ssao(in: FsOut) -> @location(0) vec4<f32> {
    let dims = vec2<i32>(max(textureDimensions(scene_depth), vec2<u32>(1u)));
    let center_pix = clamp(vec2<i32>(in.uv * vec2<f32>(dims)), vec2<i32>(0), dims - vec2<i32>(1));
    let center_ndc = textureLoad(scene_depth, center_pix, 0);
    let center_z = linear_depth_pf(center_ndc);
    if center_ndc >= 0.9999 || center_ndc <= 0.021 {
        return vec4<f32>(1.0, center_z, 0.0, 1.0);
    }
    let radius_px = clamp(pf.ssao_params.y * 12.0 / max(center_z * 0.15, 0.55), 3.0, 22.0);
    let base_angle = ign(in.clip.xy) * 6.2831853;
    let golden_angle = 2.3999632;
    let max_dz = pf.ssao_params.y * 2.5;
    var occ = 0.0;
    for (var k = 0; k < 12; k = k + 1) {
        let ang = base_angle + f32(k) * golden_angle;
        let rad = sqrt((f32(k) + 0.5) / 12.0) * radius_px;
        let offset = vec2<i32>(round(vec2<f32>(cos(ang), sin(ang)) * rad));
        let spix = clamp(center_pix + offset, vec2<i32>(0), dims - vec2<i32>(1));
        let s_ndc = textureLoad(scene_depth, spix, 0);
        if s_ndc <= 0.021 {
            continue;
        }
        let sz = linear_depth_pf(s_ndc);
        let dz = center_z - sz;
        if dz > 0.025 && dz < max_dz {
            let range_w = 1.0 - smoothstep(0.0, max_dz, dz);
            occ += range_w;
        }
    }
    let ao = 1.0 - clamp((occ / 12.0) * pf.ssao_params.z * 1.15, 0.0, 0.82);
    return vec4<f32>(ao, center_z, 0.0, 1.0);
}

@fragment
fn fs_ssao_blur(in: FsOut) -> @location(0) vec4<f32> {
    let dir = vec2<f32>(pf.misc_params.w, pf.blur_params.x);
    let center = textureSampleLevel(src_tex, pf_sampler, in.uv, 0.0);
    let cz = center.g;
    if cz >= 199.0 {
        return vec4<f32>(1.0, cz, 0.0, 1.0);
    }
    var ao_sum = center.r;
    var w_sum = 1.0;
    for (var k = -4; k <= 4; k = k + 1) {
        if k == 0 {
            continue;
        }
        let s_uv = clamp(in.uv + dir * f32(k), vec2<f32>(0.001), vec2<f32>(0.999));
        let s = textureSampleLevel(src_tex, pf_sampler, s_uv, 0.0);
        let rel_dz = abs(s.g - cz) / max(cz, 0.25);
        let depth_w = 1.0 - smoothstep(0.02, 0.08, rel_dz);
        let spatial_w = exp(-0.5 * f32(k * k) / 4.0);
        let w = spatial_w * depth_w;
        ao_sum += s.r * w;
        w_sum += w;
    }
    return vec4<f32>(ao_sum / max(w_sum, 0.0001), cz, 0.0, 1.0);
}

fn eval_composite_linear(uv: vec2<f32>) -> vec3<f32> {
    let c = uv - vec2<f32>(0.5);
    let aspect = max(pf.blur_params.y, 0.1);
    let r2 = dot(c * vec2<f32>(aspect, 1.0), c * vec2<f32>(aspect, 1.0))
        / (0.25 * (aspect * aspect + 1.0));
    let damage = clamp(pf.fx_params.x, 0.0, 1.0);
    let ca = pf.shadow_tint.w + damage * 0.006;

    var hdr = textureSampleLevel(src_tex, pf_sampler, uv, 0.0).rgb;
    if ca > 1e-5 {
        let off = c * r2 * ca;
        let r = textureSampleLevel(src_tex, pf_sampler, clamp(uv + off, vec2<f32>(0.001), vec2<f32>(0.999)), 0.0).r;
        let b = textureSampleLevel(src_tex, pf_sampler, clamp(uv - off, vec2<f32>(0.001), vec2<f32>(0.999)), 0.0).b;
        hdr = vec3<f32>(r, hdr.g, b);
    }

    let dof_on = pf.dof_params.x > 0.5;
    if dof_on {
        let dims = vec2<i32>(max(textureDimensions(scene_depth), vec2<u32>(1u)));
        let center_pix = clamp(vec2<i32>(uv * vec2<f32>(dims)), vec2<i32>(0), dims - vec2<i32>(1));
        let center_z = linear_depth_pf(textureLoad(scene_depth, center_pix, 0));
        let focus_dist = pf.dof_params.y;
        let focus_range = max(pf.dof_params.z, 0.2);
        let bokeh = clamp(pf.dof_params.w, 0.0, 8.0);
        let coc = clamp((abs(center_z - focus_dist) - focus_range * 0.2) / focus_range, 0.0, 1.0) * bokeh;
        if coc > 0.05 {
            let taps = array<vec2<f32>, 8>(
                vec2<f32>(1.0, 0.0), vec2<f32>(-1.0, 0.0),
                vec2<f32>(0.0, 1.0), vec2<f32>(0.0, -1.0),
                vec2<f32>(0.707, 0.707), vec2<f32>(-0.707, 0.707),
                vec2<f32>(0.707, -0.707), vec2<f32>(-0.707, -0.707),
            );
            var acc = hdr;
            let ts = pf.bloom_params.zw;
            for (var k = 0; k < 8; k = k + 1) {
                let s_uv = clamp(uv + taps[k] * ts * (coc * 1.6), vec2<f32>(0.001), vec2<f32>(0.999));
                acc += textureSampleLevel(src_tex, pf_sampler, s_uv, 0.0).rgb;
            }
            hdr = mix(hdr, acc * (1.0 / 9.0), clamp(coc * 0.42, 0.0, 0.92));
        }
    }

    let ads_blur = clamp(pf.highlight_tint.w, 0.0, 1.0);
    if ads_blur > 1e-4 {
        let soft = textureSampleLevel(bloom_tex, pf_sampler, uv, 0.0).rgb;
        hdr = mix(hdr, soft, ads_blur * 0.72 * smoothstep(0.22, 0.85, r2));
    }

    if pf.ssao_params.x > 0.5 {
        let ao = textureSampleLevel(ao_tex, pf_sampler, uv, 0.0).r;
        hdr *= ao;
    }

    if pf.params.z > 0.5 {
        let bloom = textureSampleLevel(bloom_tex, pf_sampler, uv, 0.0).rgb;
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
        let exposed = out_col * exposure;
        let aces = tonemap_aces(exposed);
        let agx_mix = clamp(pf.grade_params.x, 0.0, 1.0);
        if agx_mix > 1e-4 {
            out_col = mix(aces, tonemap_agx(exposed), agx_mix);
        } else {
            out_col = aces;
        }
    } else if mode == 4u {
        let exposed = out_col * exposure;
        let agx = tonemap_agx(exposed);
        let agx_mix = clamp(pf.grade_params.x, 0.0, 1.0);
        if agx_mix > 1e-4 && agx_mix < 0.9999 {
            out_col = mix(tonemap_aces(exposed), agx, agx_mix);
        } else {
            out_col = agx;
        }
    }

    // Cinematic split-tone, S-curve contrast, saturation, vignette, and damage pulse
    let l_tint = luma_709(out_col);
    out_col *= mix(pf.shadow_tint.rgb, pf.highlight_tint.rgb, smoothstep(0.03, 0.55, l_tint));

    let contrast = clamp(pf.grade_params.y, 0.0, 1.0);
    if contrast > 1e-4 {
        let c01 = clamp(out_col, vec3<f32>(0.0), vec3<f32>(1.0));
        out_col = mix(out_col, c01 * c01 * (3.0 - 2.0 * c01), contrast);
    }

    let sat = clamp(pf.grade_params.z * (1.0 - 0.45 * damage), 0.0, 2.0);
    if abs(sat - 1.0) > 1e-4 {
        let l_sat = luma_709(out_col);
        out_col = mix(vec3<f32>(l_sat), out_col, sat);
    }

    let vig = pf.grade_params.w + ads_blur * 0.20;
    if vig > 1e-4 {
        let vr = smoothstep(0.15 - ads_blur * 0.08, 1.05, r2);
        out_col *= max(1.0 - vig * vr * vr * (3.0 - 2.0 * vr), 0.0);
    }

    if damage > 1e-4 {
        let edge = smoothstep(0.18, 1.0, r2);
        out_col = mix(
            out_col,
            vec3<f32>(0.55, 0.02, 0.01) * (0.35 + l_tint),
            clamp(damage * edge * 0.85, 0.0, 1.0),
        );
    }

    return clamp(out_col, vec3<f32>(0.0), vec3<f32>(1.0));
}

@fragment
fn fs_composite(in: FsOut) -> @location(0) vec4<f32> {
    return vec4<f32>(eval_composite_linear(in.uv), 1.0);
}

@fragment
fn fs_composite_ldr(in: FsOut) -> @location(0) vec4<f32> {
    let lin = eval_composite_linear(in.uv);
    let srgb = linear_to_srgb(lin);
    return vec4<f32>(srgb, luma_601(srgb));
}

@fragment
fn fs_final_fxaa(in: FsOut) -> @location(0) vec4<f32> {
    let ts = pf.bloom_params.zw;
    let m = textureSampleLevel(src_tex, pf_sampler, in.uv, 0.0);
    let nw = textureSampleLevel(src_tex, pf_sampler, in.uv + vec2<f32>(-ts.x, -ts.y), 0.0);
    let ne = textureSampleLevel(src_tex, pf_sampler, in.uv + vec2<f32>(ts.x, -ts.y), 0.0);
    let sw = textureSampleLevel(src_tex, pf_sampler, in.uv + vec2<f32>(-ts.x, ts.y), 0.0);
    let se = textureSampleLevel(src_tex, pf_sampler, in.uv + vec2<f32>(ts.x, ts.y), 0.0);

    let l_min = min(m.a, min(min(nw.a, ne.a), min(sw.a, se.a)));
    let l_max = max(m.a, max(max(nw.a, ne.a), max(sw.a, se.a)));
    let contrast = l_max - l_min;

    var col = m.rgb;
    if pf.fx_params.y > 0.5 && contrast > max(0.0312, l_max * 0.10) {
        var dir = vec2<f32>(-((nw.a + ne.a) - (sw.a + se.a)), (nw.a + sw.a) - (ne.a + se.a));
        let dir_reduce = max((nw.a + ne.a + sw.a + se.a) * 0.03125, 0.0078125);
        let rcp = 1.0 / (min(abs(dir.x), abs(dir.y)) + dir_reduce);
        dir = clamp(dir * rcp, vec2<f32>(-8.0), vec2<f32>(8.0)) * ts;
        let a = 0.5 * (
            textureSampleLevel(src_tex, pf_sampler, in.uv + dir * (1.0 / 3.0 - 0.5), 0.0)
            + textureSampleLevel(src_tex, pf_sampler, in.uv + dir * (2.0 / 3.0 - 0.5), 0.0)
        );
        let b = a * 0.5 + 0.25 * (
            textureSampleLevel(src_tex, pf_sampler, in.uv - dir * 0.5, 0.0)
            + textureSampleLevel(src_tex, pf_sampler, in.uv + dir * 0.5, 0.0)
        );
        col = select(b.rgb, a.rgb, b.a < l_min || b.a > l_max);
    }

    // Edge-aware unsharp mask (backs off on strong FXAA edges)
    let sharpen = pf.fx_params.z;
    if sharpen > 1e-4 {
        let blur = (nw.rgb + ne.rgb + sw.rgb + se.rgb) * 0.25;
        col += (m.rgb - blur) * sharpen * (1.0 - smoothstep(0.04, 0.22, contrast));
    }

    // Luminance-weighted animated film grain
    let grain = pf.fx_params.w;
    if grain > 1e-4 {
        let seed = in.clip.xy + fract(pf.misc_params.y * vec2<f32>(7.31, 3.17)) * vec2<f32>(311.7, 173.3);
        let g = hash12(seed) + hash12(seed + 57.3) - 1.0;
        let l = luma_601(col);
        col += g * grain * mix(1.0, 0.30, smoothstep(0.25, 0.90, l)) * (0.35 + 0.65 * smoothstep(0.0, 0.08, l));
    }

    // Triangular-PDF anti-banding dither
    if pf.misc_params.x > 0.5 {
        let d = (hash12(in.clip.xy * 1.37 + 11.0) + hash12(in.clip.xy * 0.71 + 3.0) - 1.0) / 255.0;
        col += d;
    }

    col = clamp(col, vec3<f32>(0.0), vec3<f32>(1.0));
    if pf.misc_params.z > 0.5 {
        col = srgb_to_linear(col);
    }
    return vec4<f32>(col, 1.0);
}

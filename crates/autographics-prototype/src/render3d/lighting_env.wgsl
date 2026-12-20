struct DirLightGpu {
    dir: vec4<f32>,
    color_energy: vec4<f32>,
};

struct PointLightGpu {
    pos_dist: vec4<f32>,
    color_energy: vec4<f32>,
    extra: vec4<f32>,
};

struct SpotLightGpu {
    pos_dist: vec4<f32>,
    dir_cos_inner: vec4<f32>,
    color_energy: vec4<f32>,
    extra: vec4<f32>,
};

struct LightingEnvUniform {
    vp: mat4x4<f32>,
    eye_pos: vec4<f32>,
    counts: vec4<u32>,
    hemi_sky_energy: vec4<f32>,
    hemi_ground: vec4<f32>,
    env_params: vec4<f32>,
    env_sky: vec4<f32>,
    env_horizon: vec4<f32>,
    env_ground: vec4<f32>,
    fog_color_mode: vec4<f32>,
    fog_params: vec4<f32>,
    sky_sun_turbidity: vec4<f32>,
    sky_scatter: vec4<f32>,
    dirs: array<DirLightGpu, 4>,
    points: array<PointLightGpu, 16>,
    spots: array<SpotLightGpu, 8>,
    shadow_vp: mat4x4<f32>,
    shadow_params: vec4<f32>,
    view_vp: mat4x4<f32>,
    wet: vec4<f32>, // plane Y, strength, seconds, reflected pass
};

struct GpuLitInstance {
    model: mat4x4<f32>,
    color: vec4<f32>,
    pbr: vec4<f32>,
    emissive: vec4<f32>,
    uv_params: vec4<f32>,
};

@group(0) @binding(0) var<uniform> scene: LightingEnvUniform;
@group(0) @binding(1) var<storage, read> instances: array<GpuLitInstance>;
@group(0) @binding(4) var<storage, read> clustered_lights: array<PointLightGpu>;
@group(0) @binding(5) var<storage, read> cluster_grid: array<u32>;
@group(0) @binding(6) var shadow_map: texture_depth_2d;
@group(0) @binding(7) var shadow_sampler: sampler_comparison;
@group(0) @binding(8) var ibl_prefiltered: texture_cube<f32>;
@group(0) @binding(9) var ibl_irradiance: texture_cube<f32>;
@group(0) @binding(10) var ibl_brdf_lut: texture_2d<f32>;
@group(0) @binding(11) var ibl_sampler: sampler;
@group(0) @binding(12) var reflection_tex: texture_2d<f32>;

@group(1) @binding(0) var mesh_tex: texture_2d<f32>;
@group(1) @binding(1) var mesh_sampler: sampler;

@group(2) @binding(0) var mat_albedo: texture_2d<f32>;
@group(2) @binding(1) var mat_normal: texture_2d<f32>;
@group(2) @binding(2) var mat_roughness: texture_2d<f32>;
@group(2) @binding(3) var mat_metallic: texture_2d<f32>;
@group(2) @binding(4) var mat_emissive: texture_2d<f32>;
@group(2) @binding(5) var mat_sampler: sampler;

struct VertexOut {
    @builtin(position) clip: vec4<f32>,
    @location(0) normal: vec3<f32>,
    @location(1) world_pos: vec3<f32>,
    @location(2) color: vec4<f32>,
    @location(3) pbr: vec4<f32>,
    @location(4) emissive: vec4<f32>,
    @location(5) uv: vec2<f32>,
    @location(6) uv_params: vec4<f32>,
};

fn safe_unit(v: vec3<f32>) -> vec3<f32> {
    let m = max(max(abs(v.x), abs(v.y)), abs(v.z));
    if m > 0.0 {
        let s = v / m;
        return s * inverseSqrt(dot(s, s));
    }
    return vec3<f32>(0.0);
}

fn transform_normal(model: mat4x4<f32>, n: vec3<f32>) -> vec3<f32> {
    let c0 = model[0].xyz;
    let c1 = model[1].xyz;
    let c2 = model[2].xyz;
    let adj0 = cross(c1, c2);
    let adj1 = cross(c2, c0);
    let adj2 = cross(c0, c1);
    let det = dot(c0, adj0);
    let sign = select(-1.0, 1.0, det >= 0.0);
    let normal_mat = mat3x3<f32>(adj0, adj1, adj2);
    return safe_unit((normal_mat * n) * sign);
}

fn lit_vertex(
    ii: u32,
    vi: u32,
    position: vec3<f32>,
    normal: vec3<f32>,
    vert_color: vec4<f32>,
    uv: vec2<f32>,
) -> VertexOut {
    let inst = instances[ii];
    let flags = u32(inst.pbr.w + 0.5);
    let billboard = (flags & 64u) != 0u;
    let is_view_space = (flags & 512u) != 0u;
    var local = DeformedVertex(position, normal);
    if (flags & 128u) != 0u {
        local = deform_vertex(u32(inst.emissive.w), vi, local);
    }
    var world = inst.model * vec4<f32>(local.position, 1.0);
    if billboard {
        world = particle_billboard(scene.vp, inst.model, position.xy);
    }
    let clip = select(scene.vp * world, scene.view_vp * world, is_view_space);
    return VertexOut(
        clip,
        transform_normal(inst.model, local.normal),
        world.xyz,
        inst.color * vert_color,
        inst.pbr,
        inst.emissive,
        uv,
        inst.uv_params,
    );
}

@vertex
fn vs_plain(
    @builtin(instance_index) ii: u32,
    @builtin(vertex_index) vi: u32,
    @location(0) position: vec3<f32>,
    @location(1) normal: vec3<f32>,
    @location(2) vert_color: vec4<f32>,
) -> VertexOut {
    return lit_vertex(ii, vi, position, normal, vert_color, vec2<f32>(0.0));
}

@vertex
fn vs_textured(
    @builtin(instance_index) ii: u32,
    @builtin(vertex_index) vi: u32,
    @location(0) position: vec3<f32>,
    @location(1) normal: vec3<f32>,
    @location(2) vert_color: vec4<f32>,
    @location(3) uv: vec2<f32>,
) -> VertexOut {
    return lit_vertex(ii, vi, position, normal, vert_color, uv);
}

fn shadow_clip_pos(ii: u32, vi: u32, position: vec3<f32>, normal: vec3<f32>) -> vec4<f32> {
    let inst = instances[ii];
    let flags = u32(inst.pbr.w + 0.5);
    var local = DeformedVertex(position, normal);
    if (flags & 128u) != 0u {
        local = deform_vertex(u32(inst.emissive.w), vi, local);
    }
    let world = inst.model * vec4<f32>(local.position, 1.0);
    return scene.shadow_vp * world;
}

@vertex
fn vs_shadow_plain(
    @builtin(instance_index) ii: u32,
    @builtin(vertex_index) vi: u32,
    @location(0) position: vec3<f32>,
    @location(1) normal: vec3<f32>,
    @location(2) _vert_color: vec4<f32>,
) -> @builtin(position) vec4<f32> {
    return shadow_clip_pos(ii, vi, position, normal);
}

@vertex
fn vs_shadow_textured(
    @builtin(instance_index) ii: u32,
    @builtin(vertex_index) vi: u32,
    @location(0) position: vec3<f32>,
    @location(1) normal: vec3<f32>,
    @location(2) _vert_color: vec4<f32>,
    @location(3) _uv: vec2<f32>,
) -> @builtin(position) vec4<f32> {
    return shadow_clip_pos(ii, vi, position, normal);
}

fn shadow_ign(p: vec2<f32>) -> f32 {
    return fract(52.9829189 * fract(dot(p, vec2<f32>(0.06711056, 0.00583715))));
}

fn sample_directional_shadow(world_pos: vec3<f32>, n: vec3<f32>, l: vec3<f32>, frag_xy: vec2<f32>) -> f32 {
    let ndl_clamped = clamp(dot(n, l), 0.0, 1.0);
    let slope_factor = 1.0 - ndl_clamped;
    let normal_offset = 0.015 + 0.045 * slope_factor;
    let clip = scene.shadow_vp * vec4<f32>(world_pos + n * normal_offset, 1.0);
    let ndc = clip.xyz / max(abs(clip.w), 0.0001);
    let uv = vec2<f32>(ndc.x * 0.5 + 0.5, 0.5 - ndc.y * 0.5);
    let in_bounds = uv.x >= 0.0 && uv.x <= 1.0 && uv.y >= 0.0 && uv.y <= 1.0 && ndc.z >= 0.0 && ndc.z <= 1.0;
    let bias = scene.shadow_params.y * (0.45 + 1.85 * slope_factor);
    let ref_z = clamp(ndc.z - bias, 0.0, 1.0);
    let texel = scene.shadow_params.z;
    let rot = shadow_ign(frag_xy) * 6.2831853;
    let golden = 2.3999632;
    let filter_r = texel * 1.75;

    var pcf = 0.0;
    for (var k = 0; k < 16; k += 1) {
        let r = sqrt((f32(k) + 0.5) / 16.0) * filter_r;
        let ang = rot + f32(k) * golden;
        let suv = clamp(uv + vec2<f32>(cos(ang), sin(ang)) * r, vec2<f32>(0.0), vec2<f32>(1.0));
        pcf += textureSampleCompare(shadow_map, shadow_sampler, suv, ref_z);
    }
    let vis = mix(1.0, pcf / 16.0, scene.shadow_params.x);
    return select(1.0, vis, in_bounds && scene.shadow_params.x > 0.0);
}

// Close-up receivers use the orthographic light's actual world units per
// texel. The general scene offsets are centimetres, larger than a nostril.
// Keep the original comparison intact for distant cascades and other assets.
fn skin_contact(p: vec3<f32>, g: vec3<f32>, l: vec3<f32>, original: f32, weight: f32) -> f32 {
    let texel = scene.shadow_params.z;
    let light_x = vec3<f32>(scene.shadow_vp[0].x, scene.shadow_vp[1].x, scene.shadow_vp[2].x);
    let texel_m = 2.0 * texel / max(length(light_x), 0.0001);
    let blend = weight * (1.0 - smoothstep(0.002,0.005,texel_m));
    if blend <= 0.0 || scene.shadow_params.x <= 0.0 { return original; }
    let slope = 1.0 - clamp(dot(g,l),0.0,1.0);
    let offset = clamp(texel_m * (0.38 + slope*0.94),0.000085,0.0018);
    let clip = scene.shadow_vp * vec4<f32>(p + g*offset, 1.0);
    let uv = vec2<f32>(clip.x*0.5+0.5,0.5-clip.y*0.5);
    if any(uv < vec2<f32>(2.0*texel)) || any(uv > vec2<f32>(1.0-2.0*texel))
        || clip.z <= 0.0 || clip.z >= 1.0 { return original; }
    // Convert a sub-millimetre depth allowance into this map's depth units.
    let depth_m = abs((scene.shadow_vp * vec4<f32>(l,0.0)).z);
    let z = clip.z - min(scene.shadow_params.y, depth_m*(0.000055+0.23*offset));
    var sum = 0.0;
    for (var i = -1; i <= 1; i += 1) {
        for (var j = -1; j <= 1; j += 1) {
            let tap = vec2<f32>(f32(i),f32(j));
            let k = (2.0-abs(tap.x))*(2.0-abs(tap.y));
            sum += k*textureSampleCompareLevel(shadow_map,shadow_sampler,uv+tap*texel,z);
        }
    }
    return mix(original,mix(1.0,sum/16.0,scene.shadow_params.x),blend);
}

// Directional shadow projection is orthographic, so constant world-space
// steps also give constant shadow UV/depth steps. Ignore out-of-map samples.
fn shaft_visibility(p: vec3<f32>, frag_xy: vec2<f32>) -> f32 {
    let d = p - scene.eye_pos.xyz;
    let range = min(32.0, length(d));
    let start = scene.shadow_vp * vec4<f32>(scene.eye_pos.xyz, 1.0);
    let delta = scene.shadow_vp * vec4<f32>(safe_unit(d) * (range / 24.0), 0.0);
    var step_clip = start + delta * shadow_ign(frag_xy);
    var amount = 0.0;
    for (var k = 0; k < 24; k++) {
        let uvz = step_clip.xyz * vec3<f32>(0.5, -0.5, 1.0) + vec3<f32>(0.5, 0.5, 0.0);
        if all(uvz > vec3<f32>(0.0)) && all(uvz < vec3<f32>(1.0)) {
            amount += textureSampleCompareLevel(shadow_map, shadow_sampler, uvz.xy, uvz.z - scene.shadow_params.y);
        }
        step_clip += delta;
    }
    return amount * range / 768.0;
}

fn geometry_term(cosine: f32, a_squared: f32) -> f32 {
    return 2.0 * cosine / max(cosine + sqrt(a_squared + (1.0 - a_squared) * cosine * cosine), 0.00001);
}

fn eval_direct_brdf(
    base: vec3<f32>,
    metallic: f32,
    a_squared: f32,
    f0: vec3<f32>,
    n: vec3<f32>,
    v: vec3<f32>,
    nv: f32,
    l: vec3<f32>,
    radiance: vec3<f32>,
) -> vec3<f32> {
    let pi = 3.141592653589793;
    let nl = clamp(dot(n, l), 0.0, 1.0);
    if nl <= 0.0 {
        return vec3<f32>(0.0);
    }
    let h = safe_unit(v + l);
    let nh = clamp(dot(n, h), 0.0, 1.0);
    let vh = clamp(dot(v, h), 0.0, 1.0);
    let nh_sq = nh * nh;
    let slope = (1.0 - nh_sq) + nh_sq * a_squared;
    let dist_d = a_squared / max(pi * slope * slope, 0.000001);
    let fresnel = f0 + (vec3<f32>(1.0) - f0) * pow(1.0 - vh, 5.0);
    let diffuse = (vec3<f32>(1.0) - fresnel) * (1.0 - metallic) * base / pi;
    let geom = geometry_term(nv, a_squared) * geometry_term(nl, a_squared);
    let specular = dist_d * geom * fresnel / max(4.0 * nv * nl, 0.000001);
    return (diffuse + specular) * radiance * nl;
}

fn distance_attenuation(d: f32, distance_limit: f32, decay: f32) -> f32 {
    var cutoff = 1.0;
    if distance_limit > 0.0 {
        let ratio = d / distance_limit;
        let r2 = ratio * ratio;
        let r4 = r2 * r2;
        let w = clamp(1.0 - r4, 0.0, 1.0);
        cutoff = w * w;
    }
    return cutoff / max(pow(max(d, 0.0001), decay), 0.0001);
}

fn sample_procedural_env(dir: vec3<f32>, kind: u32) -> vec3<f32> {
    if kind == 1u {
        // Procedural RoomEnvironment-style architectural light boxes
        let base_room = vec3<f32>(0.18, 0.19, 0.21);
        let ceil_box = smoothstep(0.45, 0.78, dir.y) * vec3<f32>(1.35, 1.32, 1.25);
        let warm_box = smoothstep(0.55, 0.85, dot(dir, normalize(vec3<f32>(0.7, 0.3, 0.6))))
            * vec3<f32>(1.05, 0.85, 0.65);
        let cool_box = smoothstep(0.55, 0.85, dot(dir, normalize(vec3<f32>(-0.8, 0.25, 0.4))))
            * vec3<f32>(0.45, 0.68, 0.98);
        return base_room + ceil_box + warm_box + cool_box;
    } else if kind == 2u {
        // Sky dome reflection
        let up_t = smoothstep(-0.15, 0.65, dir.y);
        let base_grad = mix(scene.env_ground.rgb, mix(scene.env_horizon.rgb, scene.env_sky.rgb, smoothstep(0.0, 0.55, max(dir.y, 0.0))), up_t);
        let sun_dot = max(dot(dir, safe_unit(scene.sky_sun_turbidity.xyz)), 0.0);
        let sun_glint = pow(sun_dot, 32.0) * vec3<f32>(1.6, 1.35, 1.05);
        return base_grad + sun_glint;
    } else if kind == 3u {
        // 3-point studio dome
        let up_t = smoothstep(-0.25, 0.75, dir.y);
        let grad = mix(scene.env_ground.rgb, mix(scene.env_horizon.rgb, scene.env_sky.rgb, up_t), smoothstep(-0.2, 0.25, dir.y));
        let rim = smoothstep(0.6, 0.92, dot(dir, normalize(vec3<f32>(0.5, 0.65, -0.55)))) * vec3<f32>(1.15, 1.15, 1.2);
        return grad + rim;
    }
    return vec3<f32>(0.0);
}

fn perturb_normal_grad(
    n: vec3<f32>,
    q0: vec3<f32>,
    q1: vec3<f32>,
    st0: vec2<f32>,
    st1: vec2<f32>,
    encoded: vec3<f32>,
    scale: f32,
) -> vec3<f32> {
    let ts = vec3<f32>(
        (encoded.x * 2.0 - 1.0) * scale,
        (encoded.y * 2.0 - 1.0) * scale,
        encoded.z * 2.0 - 1.0,
    );
    let det = st0.x * st1.y - st1.x * st0.y;
    if abs(det) <= 1e-12 {
        return n;
    }
    let s = select(-1.0, 1.0, det > 0.0);
    let t_raw = (q0 * st1.y - q1 * st0.y) * s;
    let b_raw = (q1 * st0.x - q0 * st1.x) * s;
    let t_ortho = t_raw - n * dot(n, t_raw);
    let b_ortho = b_raw - n * dot(n, b_raw);
    let t_len2 = dot(t_ortho, t_ortho);
    let b_len2 = dot(b_ortho, b_ortho);
    if t_len2 <= 1e-12 || b_len2 <= 1e-12 {
        return n;
    }
    let t = t_ortho * inverseSqrt(t_len2);
    let b = b_ortho * inverseSqrt(b_len2);
    let tbn = mat3x3<f32>(t, b, n);
    return safe_unit(tbn * ts);
}

fn world_weathering_hash(p: vec3<f32>) -> f32 {
    var q = fract(p * vec3<f32>(0.1031, 0.1030, 0.0973));
    q += dot(q, q.yxz + 33.33);
    return fract((q.x + q.y) * q.z);
}

fn world_noise_3d(p: vec3<f32>) -> f32 {
    let i = floor(p);
    let f = fract(p);
    let u = f * f * (vec3<f32>(3.0) - 2.0 * f);
    let n000 = world_weathering_hash(i + vec3<f32>(0.0, 0.0, 0.0));
    let n100 = world_weathering_hash(i + vec3<f32>(1.0, 0.0, 0.0));
    let n010 = world_weathering_hash(i + vec3<f32>(0.0, 1.0, 0.0));
    let n110 = world_weathering_hash(i + vec3<f32>(1.0, 1.0, 0.0));
    let n001 = world_weathering_hash(i + vec3<f32>(0.0, 0.0, 1.0));
    let n101 = world_weathering_hash(i + vec3<f32>(1.0, 0.0, 1.0));
    let n011 = world_weathering_hash(i + vec3<f32>(0.0, 1.0, 1.0));
    let n111 = world_weathering_hash(i + vec3<f32>(1.0, 1.0, 1.0));
    let nx00 = mix(n000, n100, u.x);
    let nx10 = mix(n010, n110, u.x);
    let nx01 = mix(n001, n101, u.x);
    let nx11 = mix(n011, n111, u.x);
    let nxy0 = mix(nx00, nx10, u.y);
    let nxy1 = mix(nx01, nx11, u.y);
    return mix(nxy0, nxy1, u.z);
}

// Reserved portrait islands carry separate optical layers. Keep diffuse
// transport separate from the specular lobe and the P2 wrap approximation.
struct OpticalLayer {
    kind: u32,
    strength: f32,
    thin: f32,
    axis: vec3<f32>,
    geometric: vec3<f32>,
    dx: vec3<f32>,
    dy: vec3<f32>,
};

// Filter direct irradiance in a local tangent patch, integrating a wider
// kernel for red light. Normal derivatives are measured per metre. This is
// a local diffusion approximation and does not blur light across silhouettes.
fn patch_irradiance(center: vec3<f32>, delta: vec3<f32>, l: vec3<f32>) -> vec3<f32> {
    let radius = vec3<f32>(0.0056, 0.00265, 0.00125);
    let cos0 = dot(center,l);
    let tilt = dot(delta,l) * radius;
    let scale = inverseSqrt(vec3<f32>(1.0) + min(dot(delta,delta), 160000.0) * radius * radius);
    return (max(vec3<f32>(cos0) + tilt, vec3<f32>(0.0)) +
            max(vec3<f32>(cos0) - tilt, vec3<f32>(0.0))) * scale;
}

fn optical_direct(layer: OpticalLayer, base: vec3<f32>, n: vec3<f32>, v: vec3<f32>, l: vec3<f32>, rad: vec3<f32>) -> vec3<f32> {
    if layer.kind == 0u {return vec3<f32>(0.0);}
    let nl = dot(n,l);
    let h = safe_unit(l+v);
    if layer.kind == 1u || layer.kind == 5u || layer.kind == 6u {
        let g = layer.geometric;
        let near = patch_irradiance(g, layer.dx*0.47, l) + patch_irradiance(g, layer.dy*0.47, l);
        let far = patch_irradiance(g, (layer.dx+layer.dy)*1.09, l) +
                  patch_irradiance(g, (layer.dx-layer.dy)*1.09, l);
        let irradiance = 0.16 * vec3<f32>(max(dot(g,l),0.0)) + 0.13*near + 0.08*far;
        let spread = (irradiance - vec3<f32>(max(nl,0.0))) * layer.strength;
        let back = max(-dot(g,l),0.0) * pow(clamp(dot(-v,l),0.0,1.0), 2.0);
        let path = (1.0-layer.thin)*2.2 / max(abs(dot(g,l)),0.22);
        let glow = exp(-vec3<f32>(0.51,1.64,2.35)*path) * back * layer.thin;
        // Broad oily reflection above the deep diffuse component. Do not
        // convolve the direct GGX lobe with the pigment field.
        let oil = 0.048 * pow(clamp(dot(g,h),0.0,1.0),21.0)*max(0.0,nl)*layer.strength;
        if layer.kind == 6u {
            // Close-up dermis: retain the resolved GGX highlight on the
            // pore normals. Broaden the warm terminator on the macro normal.
            let nl_geom = dot(g,l);
            let roll = max(0.0, 1.0 - 2.8*abs(nl_geom));
            let penumbra = vec3<f32>(0.047,0.013,0.006)*roll*roll;
            let through = vec3<f32>(0.73,0.39,0.21)*glow;
            let diffuse = base*(0.30*spread + (through+penumbra)*layer.strength);
            let soft = 0.21*oil*clamp(dot(g,v)*1.6,0.0,1.0);
            return rad*(diffuse + vec3<f32>(soft));
        }
        if layer.kind == 5u {
            // Blue is an explicit thin-area control. Alpha gates every
            // contribution, including transmission, on this free UV chart.
            return rad * (base * (spread*0.285 + glow*(0.62*layer.strength)) + vec3<f32>(oil*0.5));
        }
        return rad * (base * (spread * 0.265 + glow * 0.62) + vec3<f32>(oil));
    }
    if layer.kind == 2u || layer.kind == 3u {
        // Broad secondary reflection of a wet surface under an area light.
        let nh = clamp(dot(n,h),0.0,1.0);
        let edge = pow(1.0-clamp(dot(v,n),0.0,1.0),5.0);
        let lobe = select(0.24 * pow(nh,64.0),1.7 * pow(nh,245.0),layer.kind==2u);
        return rad * layer.strength * (lobe + edge * 0.11) * max(nl,0.0);
    }
    // Two shifted specular lobes along each strand. Derive the fibre axis
    // from the deformed UV gradients, including moving lashes and eyebrows.
    let t1 = safe_unit(layer.axis + n*0.12);
    let t2 = safe_unit(layer.axis - n*0.26);
    let a = dot(t1,h);
    let b = dot(t2,h);
    let sheen = vec3<f32>(0.095) * pow(max(1.0-a*a,0.0),42.0) +
        sqrt(max(base,vec3<f32>(0.0))) * 0.34 * pow(max(1.0-b*b,0.0),17.0);
    return rad * sheen * (0.35 + 0.65*layer.strength) * layer.thin * max(0.0,nl);
}

fn shade_lit(
    n_in: vec3<f32>,
    world_pos: vec3<f32>,
    frag_xy: vec2<f32>,
    base_in: vec3<f32>,
    alpha: f32,
    metallic_in: f32,
    roughness_in: f32,
    emissive: vec3<f32>,
    ao_in: f32,
    skin_scatter: f32,
    layer: OpticalLayer,
    is_view_space: bool,
) -> vec4<f32> {
    let n = safe_unit(n_in);
    let v = safe_unit(scene.eye_pos.xyz - world_pos);
    let nv = clamp(dot(n, v), 0.0, 1.0);
    let metallic = clamp(metallic_in, 0.0, 1.0);
    let ao = clamp(ao_in, 0.12, 1.0);
    var base = base_in;
    var roughness = clamp(roughness_in, 0.04, 1.0);
    let weathering = clamp(scene.env_params.w, 0.0, 1.0);
    if !is_view_space && weathering > 0.001 {
        let macro_n = world_noise_3d(world_pos * 0.42) - 0.5;
        let micro_n = world_noise_3d(world_pos * 3.40) - 0.5;
        let grime_y = smoothstep(0.65, 0.0, world_pos.y) * (1.0 - abs(n.y) * 0.65);
        let albedo_mod = (1.0 + (macro_n * 0.14 + micro_n * 0.08) * weathering)
            * (1.0 - grime_y * 0.24 * weathering);
        base = max(base * albedo_mod, vec3<f32>(0.0));
        roughness = clamp(
            roughness + (macro_n * 0.08 + micro_n * 0.04 + grime_y * 0.12) * weathering,
            0.04,
            1.0,
        );
    }
    let a = roughness * roughness;
    let a_squared = a * a;
    // Only the opt-in hydrated cornea requests the lower air/tear-film
    // reflectance. Generic portrait atlas highlights remain unchanged.
    let hydrated_f0 = select(0.04,0.0204,layer.kind==2u && layer.thin<0.0);
    let dielectric = select(hydrated_f0,0.009,layer.kind==3u && layer.thin<0.0);
    let surface_f0 = select(dielectric, mix(dielectric,0.027,layer.strength)*ao,layer.kind==6u);
    let f0 = mix(vec3<f32>(surface_f0), base, metallic);
    let spec_ao = clamp(pow(nv + ao, exp2(-16.0 * roughness - 1.0)) - 1.0 + ao, 0.0, 1.0);

    var linear = emissive;

    // 1. HemisphereLight diffuse irradiance
    if scene.counts.w != 0u {
        let hemi_w = clamp(0.5 * n.y + 0.5, 0.0, 1.0);
        let hemi_irr = mix(scene.hemi_ground.rgb, scene.hemi_sky_energy.rgb, hemi_w) * scene.hemi_sky_energy.w;
        linear += (1.0 - metallic) * base * hemi_irr * ao;
    }

    // 2. DirectionalLights (dirs[0] casts directional shadow + optional Genshin cel/rim shading)
    let dir_count = min(scene.counts.x, 4u);
    let primary_l = select(vec3<f32>(0.0, 1.0, 0.0), safe_unit(scene.dirs[0].dir.xyz), dir_count > 0u);
    var sun_shadow = sample_directional_shadow(world_pos, n, primary_l, frag_xy);
    if layer.kind == 5u || layer.kind == 6u {
        sun_shadow = skin_contact(world_pos,layer.geometric,primary_l,sun_shadow,layer.strength);
    }
    let cel_rim = scene.shadow_params.w;

    for (var i = 0u; i < dir_count; i += 1u) {
        let dl = scene.dirs[i];
        let l = safe_unit(dl.dir.xyz);
        let shadow_factor = select(1.0, sun_shadow, i == 0u);
        let rad = dl.color_energy.rgb * (dl.color_energy.a * shadow_factor);
        let pbr_direct = eval_direct_brdf(base, metallic, a_squared, f0, n, v, nv, l, rad) * mix(1.0, ao, 0.25);
        linear += optical_direct(layer,base,n,v,l,rad) * ao;
        // Warm wrapped diffuse at the terminator. ORM.a masks the head chart.
        if skin_scatter > 0.0 {
            let wrap = max(0.0, 1.0 - 2.0 * abs(dot(n, l)));
            linear += base * rad * vec3<f32>(0.11, 0.035, 0.018) * (wrap * skin_scatter * ao);
        }
        if i == 0u && cel_rim > 0.0 {
            let ndl = dot(n, l);
            let cel_band = smoothstep(-0.10, 0.26, ndl) * shadow_factor;
            let cel_tint = mix(vec3<f32>(0.42, 0.48, 0.62), vec3<f32>(1.04, 1.02, 0.98), cel_band);
            let cel_diffuse = (1.0 - metallic) * base * dl.color_energy.rgb * dl.color_energy.a * cel_tint * 0.42;
            let rim_term = pow(1.0 - nv, 3.1) * smoothstep(-0.25, 0.55, ndl) * shadow_factor;
            let rim_col = mix(base, vec3<f32>(0.92, 0.98, 1.0), 0.62) * dl.color_energy.rgb * dl.color_energy.a;
            linear += mix(pbr_direct, pbr_direct * 0.68 + cel_diffuse, cel_rim) + rim_col * (rim_term * cel_rim * 0.36);
        } else {
            linear += pbr_direct;
        }
    }

    // 3. PointLights
    let pt_count = min(scene.counts.y, 16u);
    for (var i = 0u; i < pt_count; i += 1u) {
        let pl = scene.points[i];
        let to_l = pl.pos_dist.xyz - world_pos;
        let d = length(to_l);
        if d > 0.00001 {
            let l = to_l / d;
            let atten = distance_attenuation(d, pl.pos_dist.w, pl.extra.x);
            let rad = pl.color_energy.rgb * (pl.color_energy.a * atten);
            linear += eval_direct_brdf(base, metallic, a_squared, f0, n, v, nv, l, rad);
            linear += optical_direct(layer,base,n,v,l,rad) * ao;
        }
    }

    // 3b. Clustered PointLights (W3-1)
    let clustered_total = cluster_grid[3];
    // The cluster grid is indexed in the main camera's screen coordinates.
    if clustered_total > 0u && scene.wet.w == 0.0 {
        let tiles_x = max(cluster_grid[0], 1u);
        let tiles_y = max(cluster_grid[1], 1u);
        let slices_z = max(cluster_grid[2], 1u);
        let vp_w = max(f32(cluster_grid[4]), 1.0);
        let vp_h = max(f32(cluster_grid[5]), 1.0);
        let c_far = max(bitcast<f32>(cluster_grid[7]), 1.0);
        let tx = min(u32(max(frag_xy.x, 0.0) / vp_w * f32(tiles_x)), tiles_x - 1u);
        let ty = min(u32(max(frag_xy.y, 0.0) / vp_h * f32(tiles_y)), tiles_y - 1u);
        let d_eye = length(scene.eye_pos.xyz - world_pos);
        let sz = min(u32(clamp(d_eye / c_far, 0.0, 0.999999) * f32(slices_z)), slices_z - 1u);
        let cid = (sz * tiles_y + ty) * tiles_x + tx;
        let entry_base = 8u + cid * 2u;
        let list_offset = cluster_grid[entry_base];
        let list_count = cluster_grid[entry_base + 1u];
        for (var ci = 0u; ci < list_count; ci += 1u) {
            let li = cluster_grid[list_offset + ci];
            let pl = clustered_lights[li];
            let to_l = pl.pos_dist.xyz - world_pos;
            let d = length(to_l);
            if d > 0.00001 {
                let l = to_l / d;
                let atten = distance_attenuation(d, pl.pos_dist.w, pl.extra.x);
                let rad = pl.color_energy.rgb * (pl.color_energy.a * atten);
                linear += eval_direct_brdf(base, metallic, a_squared, f0, n, v, nv, l, rad);
                linear += optical_direct(layer,base,n,v,l,rad) * ao;
            }
        }
    }

    // 4. SpotLights
    let sp_count = min(scene.counts.z, 8u);
    for (var i = 0u; i < sp_count; i += 1u) {
        let sl = scene.spots[i];
        let to_l = sl.pos_dist.xyz - world_pos;
        let d = length(to_l);
        if d > 0.00001 {
            let l = to_l / d;
            let cos_theta = dot(-l, safe_unit(sl.dir_cos_inner.xyz));
            let cos_inner = sl.dir_cos_inner.w;
            let cos_outer = sl.extra.y;
            var spot_atten = 0.0;
            if cos_inner > cos_outer + 0.00001 {
                spot_atten = smoothstep(cos_outer, cos_inner, cos_theta);
            } else {
                spot_atten = select(0.0, 1.0, cos_theta >= cos_outer);
            }
            if spot_atten > 0.0 {
                let atten = distance_attenuation(d, sl.pos_dist.w, sl.extra.x) * spot_atten;
                let rad = sl.color_energy.rgb * (sl.color_energy.a * atten);
                linear += eval_direct_brdf(base, metallic, a_squared, f0, n, v, nv, l, rad);
                linear += optical_direct(layer,base,n,v,l,rad) * ao;
            }
        }
    }

    // 5. IBL (PMREM cubemap + Split-Sum BRDF LUT when env_params.z > 0.5, else analytical envLight)
    let env_kind = u32(scene.env_params.x + 0.5);
    let refl = reflect(-v, n);
    let brdf = textureSampleLevel(ibl_brdf_lut, ibl_sampler, vec2<f32>(nv, roughness), 0.0).rg;
    let prefiltered = textureSampleLevel(ibl_prefiltered, ibl_sampler, refl, roughness * 4.0).rgb;
    let irradiance = textureSampleLevel(ibl_irradiance, ibl_sampler, n, 0.0).rgb;
    if env_kind > 0u && scene.env_params.y > 0.0 {
        let f_env = f0 + (max(vec3<f32>(1.0 - roughness), f0) - f0) * pow(1.0 - nv, 5.0);
        if scene.env_params.z > 0.5 {
            let kd = (vec3<f32>(1.0) - f_env) * (1.0 - metallic);
            let ibl_diff = kd * base * irradiance;
            let ibl_spec = prefiltered * (f_env * brdf.x + vec3<f32>(brdf.y));
            linear += (ibl_diff * ao + ibl_spec * spec_ao) * scene.env_params.y;
        } else {
            let env_diff = sample_procedural_env(n, env_kind);
            let env_sharp = sample_procedural_env(refl, env_kind);
            let env_spec = mix(env_sharp, env_diff, a);
            let ibl_diff = (vec3<f32>(1.0) - f_env) * (1.0 - metallic) * base * env_diff;
            let ibl_spec = f_env * env_spec * (1.0 - 0.55 * roughness);
            linear += (ibl_diff * ao + ibl_spec * spec_ao) * scene.env_params.y;
        }
    }

    // If no directional/point/spot/hemi/env/clustered lights are active, keep soft default ambient so objects remain visible
    if scene.counts.x == 0u && scene.counts.y == 0u && scene.counts.z == 0u && scene.counts.w == 0u && env_kind == 0u && clustered_total == 0u {
        linear += base * vec3<f32>(0.22, 0.24, 0.28);
    }

    // 6. Fog (1 = Linear, 2 = Exp2, 3 = Height)
    let fog_mode = u32(scene.fog_color_mode.w + 0.5);
    if fog_mode > 0u {
        let dist = length(scene.eye_pos.xyz - world_pos);
        var fog_factor = 0.0;
        if fog_mode == 1u {
            fog_factor = clamp((dist - scene.fog_params.x) / max(scene.fog_params.y - scene.fog_params.x, 0.0001), 0.0, 1.0);
        } else if fog_mode == 2u {
            let density = scene.fog_params.z;
            fog_factor = 1.0 - exp(-(density * dist) * (density * dist));
        } else if fog_mode == 3u {
            let density = scene.fog_params.z;
            let dist_f = 1.0 - exp(-(density * dist) * (density * dist));
            let height_f = clamp((scene.fog_params.y - world_pos.y) / max(scene.fog_params.y - scene.fog_params.x, 0.0001), 0.0, 1.0);
            fog_factor = dist_f * height_f;
        }
        linear = mix(linear, scene.fog_color_mode.rgb, clamp(fog_factor, 0.0, 1.0));
        if scene.fog_params.w > 0.0 && scene.shadow_params.x > 0.0 && !is_view_space && scene.wet.w == 0.0 {
            let align = max(0.0, dot(-v, primary_l));
            let phase = 0.04 + 0.30 * pow(align, 6.0);
            let sun = scene.dirs[0].color_energy;
            linear += phase * scene.fog_params.w * sun.rgb * sun.a * scene.shadow_params.x
                * shaft_visibility(world_pos, frag_xy) * (1.0 - fog_factor);
        }
    }

    return vec4<f32>(linear, alpha);
}

fn shade(in: VertexOut, front: bool, texel: vec3<f32>) -> vec4<f32> {
    let n = safe_unit(in.normal) * select(-1.0, 1.0, front);
    let is_view_space = (u32(in.pbr.w + 0.5) & 512u) != 0u;
    return shade_lit(n, in.world_pos, in.clip.xy, in.color.rgb * texel, in.color.a, in.pbr.x, in.pbr.y, in.emissive.rgb, 1.0, 0.0, OpticalLayer(), is_view_space);
}

@fragment
fn fs_plain(in: VertexOut, @builtin(front_facing) front: bool) -> @location(0) vec4<f32> {
    return shade(in, front, vec3<f32>(1.0));
}

@fragment
fn fs_textured(in: VertexOut, @builtin(front_facing) front: bool) -> @location(0) vec4<f32> {
    let texel = textureSample(mesh_tex, mesh_sampler, in.uv).rgb;
    return shade(in, front, texel);
}

// Expanding, short-lived rings in world space. Keep the centre and maximum
// radius inside each cell so waves never wrap across a cell boundary.
fn rain_gradient(p: vec2<f32>, seconds: f32) -> vec2<f32> {
    let cell = floor(p);
    let seed = world_weathering_hash(vec3<f32>(cell, 17.0));
    let phase = fract(seconds * 1.7 + seed * 19.0);
    let centre = vec2<f32>(seed, world_weathering_hash(vec3<f32>(cell, 3.0))) * 0.38 + 0.31;
    let rel = fract(p) - centre;
    let radius = length(rel);
    let delta = (radius - phase * 0.29) * 57.0;
    return rel / max(radius, 0.001) * delta * exp(-delta * delta)
        * (1.0 - phase) * smoothstep(0.0, 0.1, phase);
}

fn wet_reflection(p: vec3<f32>, n: vec3<f32>, roughness: f32, base: vec3<f32>) -> vec3<f32> {
    let view = scene.eye_pos.xyz - p;
    let dist = length(view);
    let grazing = 1.0 - clamp(view.y / max(dist, 0.01), 0.0, 1.0);
    let gloss = 1.0 - smoothstep(0.19, 0.66, roughness);
    let clip = scene.vp * vec4<f32>(p, 1.0);
    let coord = vec2<f32>(0.5) - 0.5 * clip.xy / max(clip.w, 0.001);
    let rings = rain_gradient(p.xz * 2.8, scene.wet.z)
        + rain_gradient(p.zx * 4.2, scene.wet.z * 0.73).yx;
    let jitter = (rings * 0.028 + n.xz * 0.032) * (1.0 - smoothstep(3.0, 18.0, dist));
    let uv = clamp(coord + jitter, vec2<f32>(0.001), vec2<f32>(0.999));
    let step_y = vec2<f32>(0.0, 1.0 + roughness * 6.0) / vec2<f32>(textureDimensions(reflection_tex));
    let c = textureSampleLevel(reflection_tex, ibl_sampler, uv, 0.0).rgb * 0.5
        + textureSampleLevel(reflection_tex, ibl_sampler, uv + step_y, 0.0).rgb * 0.25
        + textureSampleLevel(reflection_tex, ibl_sampler, uv - step_y, 0.0).rgb * 0.25;
    let weight = scene.wet.y * (0.06 + 0.94 * gloss)
        * (0.12 + 0.75 * pow(grazing, 3.0));
    return mix(base, c, weight);
}

// Integrate pigment in surface coordinates, bounded to the primary skin
// island. Use world derivatives to keep the filter scale stable under zoom.
fn pigment_pair(uv:vec2<f32>, offset:vec2<f32>, dx:vec2<f32>, dy:vec2<f32>) -> vec3<f32> {
    let lo=vec2<f32>(0.502,0.002);
    let hi=vec2<f32>(0.998,0.298);
    return 0.5*(textureSampleGrad(mat_albedo,mat_sampler,clamp(uv+offset,lo,hi),dx,dy).rgb +
                textureSampleGrad(mat_albedo,mat_sampler,clamp(uv-offset,lo,hi),dx,dy).rgb);
}

// AGE eye optics v1. The globe chart stores anterior x,y in millimetres.
// Reconstruct the moving eye frame from the deformed tangent and normal.
// No view vector, reflection or light source is baked into the iris.
fn ocular_pigment(xy: vec2<f32>, n: vec3<f32>, tangent: vec3<f32>,
                   view: vec3<f32>, radius: f32, planar: bool, aa: f32,
                   hydrated: bool, params: vec2<f32>) -> vec3<f32> {
    let rr = dot(xy,xy);
    let profile = max(0.0,1.0-rr/(6.12*6.12));
    let z = sqrt(max(0.0001,radius*radius-rr));
    let g = safe_unit(vec3<f32>(xy*(1.0+z*(4.0*0.73/(6.12*6.12))*profile),z));
    let tx = safe_unit(vec3<f32>(g.z,0.0,-g.x));
    let t = safe_unit(tangent-n*dot(n,tangent));
    let ray = refract(-view,n,1.0/1.376);
    let d = dot(ray,t)*tx + dot(ray,cross(n,t))*cross(g,tx) + dot(ray,n)*g;
    let depth = max(0.0,z+0.73*profile*profile-radius+2.48);
    if hydrated {
        // A pupil shaft, dark collarette and limbus follow the deformed
        // iris plane. Conjunctival vessels stay on the outer surface.
        let side = 2.0*params.y-1.0;
        let hit = xy + d.xy*select(depth/max(-d.z,0.15),0.0,planar)
                  - vec2<f32>(-0.31*side,0.64);
        let rho = length(hit);
        let phi = atan2(hit.y,hit.x+0.00001);
        let fine = 1.0-smoothstep(0.10,0.35,aa);
        let strand = 0.16*sin(phi*24.0+rho*.98+sin(phi*9.0))
                    +0.12*sin(phi*53.0-rho*1.33)+0.11*cos(phi*79.0+rho*.61);
        let radius_p = 1.75+0.82*params.x;
        let pupil = smoothstep(radius_p-0.16-aa,radius_p+0.15+aa,rho);
        let collar = 1.0-smoothstep(0.0,0.68,abs(rho-(radius_p+0.61+0.13*sin(phi*15.0))));
        let pigment = vec3<f32>(0.038,0.017,0.009)*(1.0+fine*strand)
                    +vec3<f32>(0.014,0.008,0.003)*collar;
        let rim = mix(pigment,vec3<f32>(0.007,0.005,0.005),smoothstep(4.02,5.37,rho));
        let iris = mix(vec3<f32>(0.0011,0.0008,0.0008),rim,pupil);
        let medial = smoothstep(5.4,11.0,-xy.x*side);
        let outer = smoothstep(5.1,12.0,abs(xy.x));
        let vessel_y = xy.y + 0.17*xy.x + 0.39*sin(1.05*xy.x + side);
        let vein = pow(max(0.0,cos(3.3*vessel_y+0.92*sin(4.4*vessel_y))),26.0);
        let white = vec3<f32>(0.375,0.340,0.321)*(1.0-outer*0.37)
                    * (vec3<f32>(1.0)-vec3<f32>(0.02,0.30,0.27)*medial)
                    * (vec3<f32>(1.0)-vec3<f32>(0.014,0.15,0.12)*fine*outer*vein);
        let colour = mix(iris,white,smoothstep(5.37-aa,6.13+aa,rho));
        let lid = smoothstep(-0.25,4.0,xy.y+0.019*xy.x*xy.x-0.062*side*xy.x);
        return colour*(1.0-0.73*lid);
    }
    let uv = xy + d.xy*select(depth/max(-d.z,0.15),0.0,planar) - vec2<f32>(0.0,0.90);
    let r = length(uv);
    let theta = atan2(uv.y,uv.x+0.00001);
    let fibre = (0.14*sin(37.0*theta+1.7*r)+0.075*sin(67.0*theta-1.8*r))
                * (1.0-smoothstep(0.18,0.48,aa));
    let pupil = smoothstep(1.88-aa,2.16+aa,r);
    let rim = 1.0-0.77*smoothstep(4.24,5.21,r);
    let iris = mix(vec3<f32>(0.0013),vec3<f32>(0.054,0.026,0.013)*rim*(1.0+fibre),pupil);
    let white = vec3<f32>(0.301,0.272,0.253)*(1.0-0.36*smoothstep(5.0,11.8,abs(xy.x)));
    let colour = mix(iris,white,smoothstep(5.39-aa,5.92+aa,r));
    return colour*(1.0-0.62*smoothstep(-0.6,4.3,xy.y));
}

// V12. Match the anterior optical surface to a spherical cap. Derive the
// eye frame from the deformed geometry so the reflected light moves with
// gaze, view and illumination. Keep the old mesh for lid contact.
fn cornea_frame(xy:vec2<f32>, radius:f32, n:vec3<f32>, tangent:vec3<f32>) -> mat3x3<f32> {
    let rr = dot(xy,xy);
    let z = sqrt(max(0.0001,radius*radius-rr));
    let h = max(0.0,1.0-rr/(6.12*6.12));
    let g = safe_unit(vec3<f32>(xy*(1.0+z*(4.0*0.73/(6.12*6.12))*h),z));
    let tx = safe_unit(vec3<f32>(g.z,0.0,-g.x));
    let t = safe_unit(tangent-n*dot(tangent,n));
    return mat3x3<f32>(t,cross(n,t),n)*transpose(mat3x3<f32>(tx,cross(g,tx),g));
}

fn cornea_base(xy:vec2<f32>, ray:vec3<f32>, pupil:f32, side:f32, aa:f32, flat_iris:bool,
               optics:vec4<f32>) -> vec3<f32> {
    let depth = max(0.0,sqrt(max(0.0,7.78*7.78-dot(xy,xy)))-4.68);
    let hit = xy + ray.xy*select(depth/max(-ray.z,0.16),0.0,flat_iris);
    let r = length(hit);
    let a = atan2(hit.y,hit.x+0.00001);
    let band = smoothstep(pupil-0.08-aa,pupil+0.10+aa,r);
    let fine = 1.0-smoothstep(0.07,0.29,aa);
    let wisp = a+0.010*sin(13.0*a+1.8*r)+0.007*sin(6.0*a-3.1*r);
    let radial = 0.20*sin(31.0*wisp+1.2*r)+0.13*sin(86.0*wisp-r)+0.12*cos(122.0*wisp-0.67*r);
    let collar = 1.0-smoothstep(0.0,0.63,abs(r-pupil-0.67-0.19*sin(18.0*wisp)-0.09*cos(23.0*a)));
    let stroma = vec3<f32>(0.032,0.016,0.010)*(1.0+radial*fine+0.17*sin(a*12.0-r))
               + vec3<f32>(0.016,0.008,0.001)*collar;
    let rim = mix(stroma,vec3<f32>(0.005,0.004,0.0035),smoothstep(4.16,5.25,r));
    let iris = mix(vec3<f32>(0.00075,0.0005,0.0005),rim,band);
    let medial = smoothstep(5.7,10.8,-xy.x*side);
    let outer = smoothstep(5.6,11.95,abs(xy.x));
    let vessel = xy.y + 0.16*xy.x + 0.46*sin(1.05*xy.x + side);
    let vein = pow(max(0.0,cos(3.3*vessel+0.92*sin(4.4*vessel))),26.0);
    // Only the opt-in V12 eye island interprets ORM as iris gain, film
    // roughness, occlusion relief and scleral gain. No light is baked here.
    let shadow = 1.0-0.5*optics.b;
    let sclera = vec3<f32>(0.35,0.315,0.298)*(1.0-0.58*shadow*outer)
                 * (vec3<f32>(1.0)-vec3<f32>(0.03,0.33,0.27)*medial)
                 * (vec3<f32>(1.0)-vec3<f32>(0.014,0.16,0.12)*fine*outer*vein);
    let colour = mix(iris*(1.0+2.5*optics.r*band),sclera*(1.0+1.5*optics.a),
                     smoothstep(5.23-aa,5.91+aa,r));
    let upper = smoothstep(-1.01,3.4,xy.y+0.022*xy.x*xy.x-0.056*side*xy.x);
    let lower = smoothstep(2.85,4.95,-xy.y+0.021*xy.x*xy.x);
    return colour*(1.0-0.82*shadow*upper)*(1.0-0.36*shadow*lower);
}

@fragment
fn fs_maps(in: VertexOut, @builtin(front_facing) front: bool) -> @location(0) vec4<f32> {
    // Compute all partial derivatives at top-level uniform control flow.
    let uv_std = in.uv * max(in.uv_params.xy, vec2<f32>(0.001));
    let duv_x = dpdx(uv_std);
    let duv_y = dpdy(uv_std);
    let ts = max(in.uv_params.z, 0.001);
    let ux = in.world_pos.zy * ts;
    let uy = in.world_pos.xz * ts;
    let uz = in.world_pos.xy * ts;
    let dux_x = dpdx(ux);
    let dux_y = dpdy(ux);
    let duy_x = dpdx(uy);
    let duy_y = dpdy(uy);
    let duz_x = dpdx(uz);
    let duz_y = dpdy(uz);
    let q0 = dpdx(in.world_pos);
    let q1 = dpdy(in.world_pos);
    let ndx = dpdx(safe_unit(in.normal));
    let ndy = dpdy(safe_unit(in.normal));

    let flags = u32(in.pbr.w + 0.5);
    let closeup = (flags & 32768u) != 0u && (flags & 4u) != 0u && in.uv_params.z <= 0.0;
    if scene.wet.w > 0.5 && in.world_pos.y < scene.wet.x {
        discard;
    }
    let n_geom = safe_unit(in.normal) * select(-1.0, 1.0, front);
    var n = n_geom;

    var alb = vec4<f32>(1.0);
    var rgh = vec4<f32>(1.0);
    var met = vec4<f32>(1.0);
    var ems = vec3<f32>(0.0);
    var nlen = 1.0;

    if in.uv_params.z > 0.0 {
        let tw_raw = pow(abs(n_geom), vec3<f32>(6.0));
        let tw = tw_raw / max(tw_raw.x + tw_raw.y + tw_raw.z, 1e-5);
        alb = textureSampleGrad(mat_albedo, mat_sampler, ux, dux_x, dux_y) * tw.x
            + textureSampleGrad(mat_albedo, mat_sampler, uy, duy_x, duy_y) * tw.y
            + textureSampleGrad(mat_albedo, mat_sampler, uz, duz_x, duz_y) * tw.z;
        rgh = textureSampleGrad(mat_roughness, mat_sampler, ux, dux_x, dux_y) * tw.x
            + textureSampleGrad(mat_roughness, mat_sampler, uy, duy_x, duy_y) * tw.y
            + textureSampleGrad(mat_roughness, mat_sampler, uz, duz_x, duz_y) * tw.z;
        met = textureSampleGrad(mat_metallic, mat_sampler, ux, dux_x, dux_y) * tw.x
            + textureSampleGrad(mat_metallic, mat_sampler, uy, duy_x, duy_y) * tw.y
            + textureSampleGrad(mat_metallic, mat_sampler, uz, duz_x, duz_y) * tw.z;
        ems = textureSampleGrad(mat_emissive, mat_sampler, ux, dux_x, dux_y).rgb * tw.x
            + textureSampleGrad(mat_emissive, mat_sampler, uy, duy_x, duy_y).rgb * tw.y
            + textureSampleGrad(mat_emissive, mat_sampler, uz, duz_x, duz_y).rgb * tw.z;
        let nx_raw = textureSampleGrad(mat_normal, mat_sampler, ux, dux_x, dux_y).rgb * 2.0 - 1.0;
        let ny_raw = textureSampleGrad(mat_normal, mat_sampler, uy, duy_x, duy_y).rgb * 2.0 - 1.0;
        let nz_raw = textureSampleGrad(mat_normal, mat_sampler, uz, duz_x, duz_y).rgb * 2.0 - 1.0;
        if (flags & 2u) != 0u {
            nlen = length(nx_raw) * tw.x + length(ny_raw) * tw.y + length(nz_raw) * tw.z;
            let nsc = in.pbr.z;
            let tx = vec3<f32>(nx_raw.xy * nsc + vec2<f32>(n_geom.z, n_geom.y), abs(nx_raw.z) * n_geom.x);
            let ty = vec3<f32>(ny_raw.xy * nsc + vec2<f32>(n_geom.x, n_geom.z), abs(ny_raw.z) * n_geom.y);
            let tz = vec3<f32>(nz_raw.xy * nsc + vec2<f32>(n_geom.x, n_geom.y), abs(nz_raw.z) * n_geom.z);
            n = safe_unit(tx.zyx * tw.x + ty.xzy * tw.y + tz.xyz * tw.z);
        }
    } else {
        alb = textureSampleGrad(mat_albedo, mat_sampler, uv_std, duv_x, duv_y);
        let tile = select(1.0,32.0,closeup);
        let nrm = textureSampleGrad(mat_normal, mat_sampler, uv_std*tile, duv_x*tile, duv_y*tile).rgb;
        rgh = textureSampleGrad(mat_roughness, mat_sampler, uv_std, duv_x, duv_y);
        met = textureSampleGrad(mat_metallic, mat_sampler, uv_std, duv_x, duv_y);
        ems = textureSampleGrad(mat_emissive, mat_sampler, uv_std, duv_x, duv_y).rgb;
        if (flags & 2u) != 0u {
            if closeup && rgh.a > 0.0 {
                // The unscaled tangent on a 1:1 facial crop is below the
                // degeneracy epsilon. Uniform scaling preserves its direction.
                let micro = perturb_normal_grad(n_geom,q0*10000.0,q1*10000.0,
                                                 duv_x*tile,duv_y*tile,nrm,in.pbr.z);
                n = safe_unit(mix(n_geom,micro,rgh.a));
                nlen = mix(1.0,length(nrm * 2.0 - 1.0),rgh.a);
            } else if !closeup {
                nlen = length(nrm * 2.0 - 1.0);
                n = perturb_normal_grad(n_geom, q0, q1, duv_x, duv_y, nrm, in.pbr.z);
            }
        }
    }

    var base = in.color.rgb;
    var alpha = in.color.a;
    if (flags & 1u) != 0u {
        base *= alb.rgb;
        alpha *= alb.a;
    }
    if (flags & 64u) != 0u {
        return vec4<f32>(base, alpha);
    }
    var metallic = in.pbr.x;
    if (flags & 8u) != 0u {
        metallic *= met.b;
    }
    var roughness = in.pbr.y;
    if (flags & 4u) != 0u {
        roughness *= rgh.g;
    }
    if (flags & 2u) != 0u {
        roughness = sqrt(roughness * roughness + clamp(1.0 - nlen, 0.0, 1.0) * 0.45);
    }
    var ao = 1.0;
    if (flags & 1024u) != 0u {
        ao = clamp(rgh.r, 0.12, 1.0);
    }
    var emissive = in.emissive.rgb;
    if (flags & 16u) != 0u {
        let base_em_sq = dot(emissive, emissive);
        emissive = select(emissive * ems, ems, base_em_sq <= 1e-6);
    }
    let is_view_space = (flags & 512u) != 0u;
    var layer = OpticalLayer();
    var skin = select(0.0, rgh.a, (flags & 4096u) != 0u && (flags & 4u) != 0u);
    if closeup {
        // Unlike the portrait atlas, no UV band implies a particular
        // anatomical region. ORM.a defines the complete activation mask.
        skin = 0.0;
        // Legacy V10 row at y=.045. The hydrated V11 row reserves
        // (.80,.125) and (.90,.125) for the matching flat-iris control.
        let hydrated = uv_std.y > 0.085;
        let planar = select(uv_std.x < 0.65,uv_std.x > 0.85,hydrated);
        let chart = uv_std - select(vec2<f32>(select(0.70,0.60,planar),0.045),
                                     vec2<f32>(select(0.80,0.90,planar),0.125),hydrated);
        // The V12 opt-in is disjoint from V10, V11 and the hair chart.
        let control = uv_std.x > 0.08;
        let chart_v12 = uv_std - vec2<f32>(select(0.04,0.12,control),0.045);
        if (flags & 65536u) != 0u && all(abs(chart_v12) < vec2<f32>(0.031)) {
            let det = duv_x.x*duv_y.y-duv_y.x*duv_x.y;
            let tangent = (q0*duv_y.y-q1*duv_x.y)*select(-1.e10,1.e10,det>0.0);
            let aa = clamp(250.0*max(length(duv_x),length(duv_y)),0.025,0.75);
            let xy = chart_v12*500.0;
            let radial = length(xy);
            let frame = cornea_frame(xy,12.0+4.0*in.color.r,n_geom,tangent);
            let cap = vec3<f32>(xy,sqrt(max(0.01,7.78*7.78-dot(xy,xy))));
            let edge = smoothstep(4.72,6.21,radial);
            n = safe_unit(mix(frame*safe_unit(cap),n_geom,edge));
            let ray = transpose(frame)*refract(-safe_unit(scene.eye_pos.xyz-in.world_pos),n,1.0/1.376);
            let use_optics = (flags & 262144u) != 0u && (flags & 4u) != 0u;
            let optics = select(vec4<f32>(0.0),rgh,use_optics);
            base = cornea_base(xy,ray,1.75+0.82*in.color.g,2.0*in.color.b-1.0,aa,control,optics);
            roughness = mix(select(0.178,0.125+0.14*optics.g,use_optics),0.52,edge);
            ao = mix(0.76,0.89,edge);
            layer.kind = 2u;
            layer.strength = mix(0.15,0.015,edge);
            layer.thin = -1.0;
        } else if (flags & 65536u) != 0u && all(abs(chart) < vec2<f32>(0.031)) {
            let det = duv_x.x*duv_y.y-duv_y.x*duv_x.y;
            let tangent = (q0*duv_y.y-q1*duv_x.y)*select(-1.e10,1.e10,det>0.0);
            let aa = clamp(250.0*max(length(duv_x),length(duv_y)),0.025,0.75);
            n = n_geom;
            base = ocular_pigment(chart*500.0,n,tangent,safe_unit(scene.eye_pos.xyz-in.world_pos),
                                   12.0+4.0*in.color.r,planar,aa,hydrated,in.color.gb);
            ao = 0.94;
            roughness = 0.135 + 0.32*smoothstep(5.8,7.8,length(chart)*500.0);
            layer.kind = 2u;
            layer.strength = 0.14;
            if hydrated {
                let edge = smoothstep(4.6,6.9,length(chart)*500.0);
                roughness = mix(0.147,0.48,edge);
                ao = mix(0.76,0.89,edge);
                layer.strength = 0.075;
                layer.thin = -1.0;
            }
        } else if (flags & 65536u) != 0u && uv_std.x < 0.09 && uv_std.y > 0.47 &&
                  uv_std.y < 0.737 && rgh.b > 0.92 && rgh.a < 0.02 {
            // V11 groom ribbons store longitudinal fibre direction in V.
            let det = duv_x.x*duv_y.y-duv_y.x*duv_x.y;
            let axis = (q1*duv_x.x-q0*duv_y.x)*select(-1.e10,1.e10,det>0.0);
            layer.axis = safe_unit(axis-n_geom*dot(axis,n_geom));
            if dot(layer.axis,layer.axis) > 0.5 && abs(det)>1.e-14 {
                layer.kind = 4u;
                layer.strength = 0.38;
                layer.thin = 0.16;
            }
        } else if (flags & 65536u) != 0u && uv_std.x>0.940 && uv_std.x<0.987 &&
                  uv_std.y>0.115 && uv_std.y<0.131 {
            // Existing film strip, lashes and brow hairs have their own
            // colour rows. Keep the rough lash bed out of the wet lobe.
            let film = uv_std.x>0.955 && uv_std.x<0.970;
            let brow = uv_std.x>=0.970;
            base = in.color.rgb;
            n = n_geom;
            ao = select(0.86,0.98,film);
            roughness = select(select(0.85,0.68,brow),0.31,film);
            layer.kind = select(3u,2u,film);
            layer.strength = select(0.0,0.115,film);
            layer.thin = -1.0;
        } else if rgh.a > 0.0 {
            layer.kind = select(5u,6u,(flags & 131072u) != 0u);
            layer.thin = rgh.b;
            layer.strength = rgh.a;
            layer.geometric = n_geom;
            layer.dx = ndx / max(max(length(q0), length(ndx)/400.0),0.00001);
            layer.dy = ndy / max(max(length(q1), length(ndy)/400.0),0.00001);
        }
    } else if (flags & 8192u) != 0u && uv_std.x >= 0.5 {
        skin = 0.0;
        layer.strength = rgh.a;
        if uv_std.y < 0.30 {
            layer.kind = 1u;
            if layer.strength > 0.001 {
                let steps = vec2<f32>(0.00165) / max(vec2<f32>(length(q0),length(q1)),vec2<f32>(0.00001));
                let dx = clamp(duv_x*steps.x,vec2<f32>(-0.008),vec2<f32>(0.008));
                let dy = clamp(duv_y*steps.y,vec2<f32>(-0.008),vec2<f32>(0.008));
                let near = 0.5*(pigment_pair(uv_std,dx,duv_x,duv_y) + pigment_pair(uv_std,dy,duv_x,duv_y));
                let far = 0.5*(pigment_pair(uv_std,(dx+dy)*1.6,duv_x,duv_y) +
                               pigment_pair(uv_std,(dx-dy)*1.6,duv_x,duv_y));
                let scattered = mix(near,far,vec3<f32>(0.6,0.22,0.08));
                base = mix(base,in.color.rgb*scattered,vec3<f32>(0.57,0.31,0.18)*layer.strength);
            }
            layer.geometric = n_geom;
            layer.thin = rgh.b;
            layer.dx = ndx / max(max(length(q0), length(ndx) / 400.0), 0.00001);
            layer.dy = ndy / max(max(length(q1), length(ndy) / 400.0), 0.00001);
        } else if uv_std.y >= 0.42 && uv_std.y < 0.46 {
            layer.kind = select(3u,2u,uv_std.x < 0.70);
        }
    }
    if (flags & 16384u) != 0u && uv_std.x >= 0.5 && uv_std.y >= 0.46 && uv_std.y < 0.50 {
        skin = 0.0;
        layer.kind = 4u;
        // The strand chart is a thin atlas strip. At distance, a coarser
        // square mip also includes the adjacent eye and garment charts.
        // Cross-fade to a filtered parametric taper and the mean hair
        // response before a single footprint spans those charts. Reuse the
        // uniformly computed derivatives to get fwidth in chart space.
        let size = vec2<f32>(0.50, 0.04) - vec2<f32>(4.0/2048.0);
        let st = clamp((uv_std - vec2<f32>(0.50, 0.46) - vec2<f32>(2.0/2048.0)) / size,
                       vec2<f32>(0.0), vec2<f32>(1.0));
        let pixel = (abs(duv_x) + abs(duv_y)) / size;
        let blur = smoothstep(0.006, 0.076, max(pixel.x, pixel.y*0.12));
        let edge = abs(2.0*st.x - 1.0);
        let radius = 0.86 - 0.48 * pow(st.y, 5.0);
        let aa = clamp(pixel.x + 1.2*pixel.y*pow(st.y,4.0), 0.012, 0.58);
        let coverage = 1.0 - smoothstep(radius-aa, radius+aa, edge);
        alpha = in.color.a * mix(alb.a, coverage, blur);
        base = mix(base, in.color.rgb*(0.58 + 0.13*st.y), blur);
        n = safe_unit(mix(n, n_geom, blur));
        roughness = mix(roughness, max(0.55, in.pbr.y*0.84), blur);
        layer.strength = mix(rgh.a, 0.5, blur);
        // Suppress sub-pixel sparkle while retaining resolved fibre lobes.
        layer.thin = mix(0.42, 1.0, alpha) * (1.0 - 0.46*blur);
        let axis = (q1*duv_x.x - q0*duv_y.x) * select(-1.0,1.0,duv_x.x*duv_y.y>duv_x.y*duv_y.x);
        layer.axis = safe_unit((axis - n_geom*dot(axis,n_geom))*100000.0);
    }
    var out_col = shade_lit(n, in.world_pos, in.clip.xy, base, alpha, metallic, roughness, emissive, ao, skin, layer, is_view_space);
    if (flags & 2048u) != 0u && scene.wet.y > 0.0 && !is_view_space
        && abs(in.world_pos.y - scene.wet.x) < 0.02 && n_geom.y > 0.95 {
        out_col = vec4<f32>(wet_reflection(in.world_pos, n, roughness, out_col.rgb), alpha);
    }
    if (flags & 256u) != 0u && alpha < 0.5 {
        discard;
    }
    if (flags & 32u) != 0u {
        return vec4<f32>(mix(vec3<f32>(1.0), out_col.rgb, out_col.a), out_col.a);
    }
    return out_col;
}

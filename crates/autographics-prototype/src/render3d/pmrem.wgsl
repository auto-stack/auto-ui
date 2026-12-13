struct IblUniform {
    env_params: vec4<f32>,    // x=kind(1=room,2=sky,3=studio), y=face_index(0..5), z=roughness, w=sample_count
    sky_color: vec4<f32>,     // xyz=sky_color, w=sun_intensity
    horizon_color: vec4<f32>, // xyz=horizon_color, w=face_size
    ground_color: vec4<f32>,  // xyz=ground_color, w=0
    sun_dir: vec4<f32>,       // xyz=sun_dir, w=0
    sun_color: vec4<f32>,     // xyz=sun_color, w=0
};

@group(0) @binding(0) var<uniform> u: IblUniform;
@group(0) @binding(1) var env_cube: texture_cube<f32>;
@group(0) @binding(2) var env_sampler: sampler;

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

const PI: f32 = 3.141592653589793;

fn face_dir(face: u32, uv: vec2<f32>) -> vec3<f32> {
    let s = uv.x * 2.0 - 1.0;
    let t = 1.0 - uv.y * 2.0;
    if face == 0u {
        return normalize(vec3<f32>(1.0, t, -s));
    } else if face == 1u {
        return normalize(vec3<f32>(-1.0, t, s));
    } else if face == 2u {
        return normalize(vec3<f32>(s, 1.0, -t));
    } else if face == 3u {
        return normalize(vec3<f32>(s, -1.0, t));
    } else if face == 4u {
        return normalize(vec3<f32>(s, t, 1.0));
    }
    return normalize(vec3<f32>(-s, t, -1.0));
}

fn radical_inverse_vdc(bits_in: u32) -> f32 {
    var bits = (bits_in << 16u) | (bits_in >> 16u);
    bits = ((bits & 0x55555555u) << 1u) | ((bits & 0xAAAAAAAAu) >> 1u);
    bits = ((bits & 0x33333333u) << 2u) | ((bits & 0xCCCCCCCCu) >> 2u);
    bits = ((bits & 0x0F0F0F0Fu) << 4u) | ((bits & 0xF0F0F0F0u) >> 4u);
    bits = ((bits & 0x00FF00FFu) << 8u) | ((bits & 0xFF00FF00u) >> 8u);
    return f32(bits) * 2.3283064365386963e-10;
}

fn hammersley(i: u32, n: u32) -> vec2<f32> {
    return vec2<f32>(f32(i) / f32(n), radical_inverse_vdc(i));
}

fn make_basis(n: vec3<f32>) -> mat3x3<f32> {
    let up = select(vec3<f32>(1.0, 0.0, 0.0), vec3<f32>(0.0, 0.0, 1.0), abs(n.z) < 0.999);
    let tangent = normalize(cross(up, n));
    let bitangent = cross(n, tangent);
    return mat3x3<f32>(tangent, bitangent, n);
}

fn importance_sample_ggx(xi: vec2<f32>, basis: mat3x3<f32>, roughness: f32) -> vec3<f32> {
    let a = roughness * roughness;
    let phi = 2.0 * PI * xi.x;
    let cos_theta = sqrt((1.0 - xi.y) / max(1.0 + (a * a - 1.0) * xi.y, 0.0001));
    let sin_theta = sqrt(max(1.0 - cos_theta * cos_theta, 0.0));
    let h = vec3<f32>(cos(phi) * sin_theta, sin(phi) * sin_theta, cos_theta);
    return normalize(basis * h);
}

fn geometry_schlick_ibl(n_dot_v: f32, roughness: f32) -> f32 {
    let a = roughness;
    let k = (a * a) / 2.0;
    return n_dot_v / max(n_dot_v * (1.0 - k) + k, 0.0001);
}

fn geometry_smith_ibl(n_dot_v: f32, n_dot_l: f32, roughness: f32) -> f32 {
    return geometry_schlick_ibl(n_dot_v, roughness) * geometry_schlick_ibl(n_dot_l, roughness);
}

@fragment
fn fs_brdf_lut(in: FsOut) -> @location(0) vec4<f32> {
    let n_dot_v = clamp(in.uv.x, 0.001, 1.0);
    let roughness = clamp(in.uv.y, 0.001, 1.0);
    let v = vec3<f32>(sqrt(max(1.0 - n_dot_v * n_dot_v, 0.0)), 0.0, n_dot_v);
    let n = vec3<f32>(0.0, 0.0, 1.0);
    let basis = make_basis(n);

    var scale = 0.0;
    var bias = 0.0;
    let sample_count = 64u;
    for (var i = 0u; i < sample_count; i = i + 1u) {
        let xi = hammersley(i, sample_count);
        let h = importance_sample_ggx(xi, basis, roughness);
        let l = normalize(2.0 * dot(v, h) * h - v);
        let n_dot_l = max(l.z, 0.0);
        let n_dot_h = max(h.z, 0.0);
        let v_dot_h = max(dot(v, h), 0.0);
        if n_dot_l > 0.0 {
            let g = geometry_smith_ibl(n_dot_v, n_dot_l, roughness);
            let g_vis = (g * v_dot_h) / max(n_dot_h * n_dot_v, 0.0001);
            let fc = pow(1.0 - v_dot_h, 5.0);
            scale += (1.0 - fc) * g_vis;
            bias += fc * g_vis;
        }
    }
    return vec4<f32>(scale / f32(sample_count), bias / f32(sample_count), 0.0, 1.0);
}

fn eval_env_radiance(dir: vec3<f32>) -> vec3<f32> {
    let kind = u32(u.env_params.x + 0.5);
    let sun_d = normalize(u.sun_dir.xyz);
    let sun_dot = max(dot(dir, sun_d), 0.0);
    let sun_i = max(u.sky_color.w, 0.0);

    if kind == 1u {
        // Architectural PMREM room with bright softbox panels
        let base_room = mix(u.ground_color.rgb, u.horizon_color.rgb, smoothstep(-0.35, 0.45, dir.y));
        let ceil_box = smoothstep(0.45, 0.78, dir.y) * vec3<f32>(1.65, 1.60, 1.50);
        let warm_box = smoothstep(0.58, 0.86, dot(dir, normalize(vec3<f32>(0.7, 0.3, 0.6))))
            * vec3<f32>(1.35, 1.05, 0.78);
        let cool_box = smoothstep(0.58, 0.86, dot(dir, normalize(vec3<f32>(-0.8, 0.25, 0.4))))
            * vec3<f32>(0.55, 0.82, 1.15);
        return base_room + ceil_box + warm_box + cool_box;
    } else if kind == 2u {
        // HDR Sky dome + Mie horizon + crisp solar disk
        let up_t = smoothstep(-0.18, 0.62, dir.y);
        let sky_grad = mix(
            u.ground_color.rgb,
            mix(u.horizon_color.rgb, u.sky_color.rgb, smoothstep(0.0, 0.55, max(dir.y, 0.0))),
            up_t,
        );
        let horizon_mie = exp(-abs(dir.y) * 7.5) * u.horizon_color.rgb * 0.45 * (0.4 + 0.6 * sun_dot);
        let aureole = pow(sun_dot, 18.0) * u.sun_color.rgb * (0.45 * sun_i);
        let sun_disk = pow(sun_dot, 256.0) * u.sun_color.rgb * (6.5 * sun_i);
        return max(sky_grad + horizon_mie + aureole + sun_disk, vec3<f32>(0.0));
    }

    // Studio (kind == 3): smooth 3-point softbox dome
    let up_t = smoothstep(-0.25, 0.75, dir.y);
    let dome = mix(
        u.ground_color.rgb,
        mix(u.horizon_color.rgb, u.sky_color.rgb, up_t),
        smoothstep(-0.2, 0.25, dir.y),
    );
    let key_box = smoothstep(0.62, 0.90, dot(dir, normalize(vec3<f32>(0.55, 0.65, -0.52))))
        * vec3<f32>(1.55, 1.50, 1.45);
    let rim_box = smoothstep(0.70, 0.94, dot(dir, normalize(vec3<f32>(-0.6, 0.4, 0.68))))
        * vec3<f32>(0.85, 1.05, 1.35);
    return dome + key_box + rim_box;
}

@fragment
fn fs_env_face(in: FsOut) -> @location(0) vec4<f32> {
    let face = u32(u.env_params.y + 0.5);
    let dir = face_dir(face, in.uv);
    return vec4<f32>(eval_env_radiance(dir), 1.0);
}

@fragment
fn fs_prefilter_face(in: FsOut) -> @location(0) vec4<f32> {
    let face = u32(u.env_params.y + 0.5);
    let roughness = clamp(u.env_params.z, 0.0, 1.0);
    let n = face_dir(face, in.uv);
    if roughness <= 0.001 {
        return vec4<f32>(textureSampleLevel(env_cube, env_sampler, n, 0.0).rgb, 1.0);
    }
    let v = n;
    let basis = make_basis(n);
    let sample_count = max(u32(u.env_params.w + 0.5), 16u);
    var prefiltered = vec3<f32>(0.0);
    var total_weight = 0.0;
    for (var i = 0u; i < sample_count; i = i + 1u) {
        let xi = hammersley(i, sample_count);
        let h = importance_sample_ggx(xi, basis, roughness);
        let l = normalize(2.0 * dot(v, h) * h - v);
        let n_dot_l = max(dot(n, l), 0.0);
        if n_dot_l > 0.0 {
            prefiltered += textureSampleLevel(env_cube, env_sampler, l, 0.0).rgb * n_dot_l;
            total_weight += n_dot_l;
        }
    }
    return vec4<f32>(prefiltered / max(total_weight, 0.0001), 1.0);
}

@fragment
fn fs_irradiance_face(in: FsOut) -> @location(0) vec4<f32> {
    let face = u32(u.env_params.y + 0.5);
    let n = face_dir(face, in.uv);
    let basis = make_basis(n);
    let sample_count = 64u;
    var irradiance = vec3<f32>(0.0);
    for (var i = 0u; i < sample_count; i = i + 1u) {
        let xi = hammersley(i, sample_count);
        let phi = 2.0 * PI * xi.x;
        // Cosine-weighted hemisphere sampling: pdf = cos(theta) / pi -> integral is exact average * pi,
        // divided by pi for normalized diffuse irradiance = straight average!
        let cos_theta = sqrt(max(1.0 - xi.y, 0.0));
        let sin_theta = sqrt(max(xi.y, 0.0));
        let tangent_dir = vec3<f32>(cos(phi) * sin_theta, sin(phi) * sin_theta, cos_theta);
        let sample_dir = normalize(basis * tangent_dir);
        irradiance += textureSampleLevel(env_cube, env_sampler, sample_dir, 0.0).rgb;
    }
    return vec4<f32>(irradiance / f32(sample_count), 1.0);
}

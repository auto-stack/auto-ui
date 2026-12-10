struct SkyUniform {
    inv_vp: mat4x4<f32>,
    eye_pos: vec4<f32>,
    sun_dir_turbidity: vec4<f32>,
    scatter_exposure: vec4<f32>,
    fog_color_mode: vec4<f32>,
    fog_params: vec4<f32>,
};

@group(0) @binding(0) var<uniform> sky: SkyUniform;

struct SkyVertexOut {
    @builtin(position) clip: vec4<f32>,
    @location(0) ndc: vec2<f32>,
};

@vertex
fn vs_sky(@builtin(vertex_index) vi: u32) -> SkyVertexOut {
    var pos = array<vec2<f32>, 3>(
        vec2<f32>(-1.0, -1.0),
        vec2<f32>(3.0, -1.0),
        vec2<f32>(-1.0, 3.0),
    );
    let xy = pos[vi];
    // z = 1.0 matches far plane cleared depth; LessEqual only shades uncovered sky pixels.
    return SkyVertexOut(vec4<f32>(xy, 1.0, 1.0), xy);
}

fn safe_unit(v: vec3<f32>) -> vec3<f32> {
    let m = max(max(abs(v.x), abs(v.y)), abs(v.z));
    if m > 0.0 {
        let s = v / m;
        return s * inverseSqrt(dot(s, s));
    }
    return vec3<f32>(0.0, 1.0, 0.0);
}

fn hg_phase(cos_theta: f32, g: f32) -> f32 {
    let g2 = g * g;
    let denom = max(1.0 + g2 - 2.0 * g * cos_theta, 0.0001);
    return (1.0 / (4.0 * 3.141592653589793)) * ((1.0 - g2) / pow(denom, 1.5));
}

@fragment
fn fs_sky(in: SkyVertexOut) -> @location(0) vec4<f32> {
    let world_h = sky.inv_vp * vec4<f32>(in.ndc, 1.0, 1.0);
    let world_pt = world_h.xyz / max(abs(world_h.w), 0.00001) * sign(world_h.w);
    let dir = safe_unit(world_pt - sky.eye_pos.xyz);

    let sun_dir = safe_unit(sky.sun_dir_turbidity.xyz);
    let turbidity = sky.sun_dir_turbidity.w;
    let rayleigh = sky.scatter_exposure.x;
    let mie_coeff = sky.scatter_exposure.y;
    let mie_g = sky.scatter_exposure.z;
    let exposure = sky.scatter_exposure.w;

    let sun_elev = clamp(sun_dir.y, -0.2, 1.0);
    let sunset = clamp(1.0 - sun_elev * 2.2, 0.0, 1.0);
    let day = clamp(sun_elev * 1.4 + 0.15, 0.05, 1.0);

    let y_up = clamp(dir.y, 0.0, 1.0);
    let air_mass = exp(-turbidity * 0.04 * (1.0 - y_up));
    let zenith_col = mix(vec3<f32>(0.08, 0.16, 0.42), vec3<f32>(0.12, 0.38, 0.85), day) * (0.4 + 0.4 * rayleigh);
    let horizon_col = mix(vec3<f32>(0.48, 0.64, 0.82), vec3<f32>(0.95, 0.52, 0.24), sunset);
    var sky_rad = mix(horizon_col, zenith_col, pow(y_up, 0.55)) * air_mass;

    // Ground bounce below horizon
    if dir.y < 0.0 {
        sky_rad = mix(horizon_col * 0.65, vec3<f32>(0.08, 0.09, 0.12), clamp(-dir.y * 4.0, 0.0, 1.0));
    }

    let cos_theta = dot(dir, sun_dir);
    let mie = hg_phase(cos_theta, mie_g) * mie_coeff * 240.0 * (1.0 + turbidity * 0.15);
    let sun_tint = mix(vec3<f32>(1.0, 0.96, 0.88), vec3<f32>(1.0, 0.55, 0.22), sunset);
    let sun_disk = smoothstep(0.9985, 0.9997, cos_theta) * 6.0;
    sky_rad += (mie + sun_disk) * sun_tint * max(day + 0.2, 0.1);

    let exposed = sky_rad * exposure;
    var linear = exposed / (vec3<f32>(1.0) + exposed);

    let fog_mode = u32(sky.fog_color_mode.w + 0.5);
    if fog_mode > 0u {
        let horizon_fog = clamp(1.0 - abs(dir.y) * 5.0, 0.0, 1.0) * 0.6;
        linear = mix(linear, sky.fog_color_mode.rgb, horizon_fog);
    }

    return vec4<f32>(linear, 1.0);
}

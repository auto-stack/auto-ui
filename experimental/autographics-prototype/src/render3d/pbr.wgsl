struct PbrDirectional {
    direction: vec4<f32>,
    color_energy: vec4<f32>,
};

struct PbrLights {
    eye: vec4<f32>,
    ambient: vec4<f32>,
    lights: array<PbrDirectional, 4>,
    control: vec4<f32>, // count, shadow-caster index (-1 for none)
};

struct PbrMaterial {
    base_metal: vec4<f32>,
    emissive_rough: vec4<f32>,
};

@group(1) @binding(0) var<uniform> pbr: PbrLights;
@group(1) @binding(1) var<storage, read> materials: array<PbrMaterial>;
@group(2) @binding(0) var pbr_image: texture_2d<f32>;
@group(2) @binding(1) var pbr_sampler: sampler;

struct PbrVertex {
    @builtin(position) clip: vec4<f32>,
    @location(0) normal: vec3<f32>,
    @location(1) world: vec3<f32>,
    @location(2) shadow_pos: vec4<f32>,
    @location(3) @interpolate(flat) material: u32,
    @location(4) uv: vec2<f32>,
};

fn pbr_vertex(ii: u32, position: vec3<f32>, normal: vec3<f32>, uv: vec2<f32>) -> PbrVertex {
    let model = instances[ii].model;
    let world = model * vec4<f32>(position, 1.0);
    return PbrVertex(camera.vp * world, transformed_normal(model, normal),
        world.xyz, light.shadow_vp * world, ii, uv);
}

@vertex
fn vs_pbr(
    @builtin(instance_index) ii: u32,
    @location(0) position: vec3<f32>,
    @location(1) normal: vec3<f32>,
) -> PbrVertex {
    return pbr_vertex(ii, position, normal, vec2<f32>(0.0));
}

@vertex
fn vs_pbr_textured(
    @builtin(instance_index) ii: u32,
    @location(0) position: vec3<f32>,
    @location(1) normal: vec3<f32>,
    @location(3) uv: vec2<f32>,
) -> PbrVertex {
    return pbr_vertex(ii, position, normal, uv);
}

fn safe_unit(vector: vec3<f32>) -> vec3<f32> {
    let magnitude = max(max(abs(vector.x), abs(vector.y)), abs(vector.z));
    if magnitude > 0.0 {
        let scaled = vector / magnitude;
        return scaled * inverseSqrt(dot(scaled, scaled));
    }
    return vec3<f32>(0.0);
}

fn geometry_term(cosine: f32, a_squared: f32) -> f32 {
    return 2.0 * cosine / (cosine + sqrt(a_squared + (1.0 - a_squared) * cosine * cosine));
}

fn shadow_visibility(position: vec4<f32>) -> f32 {
    let uv = vec2<f32>(position.x * 0.5 + 0.5, 0.5 - position.y * 0.5);
    if light.params.y > 0.5 && all(uv > vec2<f32>(0.0)) && all(uv < vec2<f32>(1.0))
        && position.z > 0.0 && position.z < 1.0 {
        return textureSampleCompareLevel(shadow_map, shadow_cmp, uv, position.z - light.params.x);
    }
    return 1.0;
}

fn shade_pbr(input: PbrVertex, front: bool, sampled_base: vec3<f32>) -> vec4<f32> {
    let pi = 3.141592653589793;
    let material = materials[input.material];
    let base = material.base_metal.rgb * sampled_base;
    let metal = material.base_metal.a;
    let rough = material.emissive_rough.a;
    let a = rough * rough;
    let a_squared = a * a;
    let normal = safe_unit(input.normal) * select(-1.0, 1.0, front);
    let view = safe_unit(pbr.eye.xyz - input.world);
    let nv = clamp(dot(normal, view), 0.0, 1.0);
    let f0 = mix(vec3<f32>(0.04), base, metal);
    var linear = material.emissive_rough.rgb + pbr.ambient.rgb * base * (1.0 - metal);
    for (var index = 0u; index < u32(pbr.control.x); index += 1u) {
        let incoming = pbr.lights[index];
        let direction = incoming.direction.xyz;
        let nl = clamp(dot(normal, direction), 0.0, 1.0);
        if nl == 0.0 || incoming.color_energy.a == 0.0 {
            continue;
        }
        let half_vector = safe_unit(view + direction);
        let nh = clamp(dot(normal, half_vector), 0.0, 1.0);
        let vh = clamp(dot(view, half_vector), 0.0, 1.0);
        // Equivalent to 1 + NoH²(a² - 1), without cancellation near NoH=1.
        let nh_squared = nh * nh;
        let slope = (1.0 - nh_squared) + nh_squared * a_squared;
        let distribution = a_squared / (pi * slope * slope);
        let fresnel = f0 + (vec3<f32>(1.0) - f0) * pow(1.0 - vh, 5.0);
        let diffuse = (vec3<f32>(1.0) - fresnel) * (1.0 - metal) * base / pi;
        let geometry = geometry_term(nv, a_squared) * geometry_term(nl, a_squared);
        let specular = distribution * geometry * fresnel / max(4.0 * nv * nl, 0.000001);
        var visibility = 1.0;
        if i32(index) == i32(pbr.control.y) {
            visibility = shadow_visibility(input.shadow_pos);
        }
        linear += (diffuse + specular) * incoming.color_energy.rgb
            * (incoming.color_energy.a * nl * visibility);
    }
    // The target encodes sRGB once. The texture view already decodes sRGB.
    return vec4<f32>(linear, 1.0);
}

@fragment
fn fs_pbr(input: PbrVertex, @builtin(front_facing) front: bool) -> @location(0) vec4<f32> {
    return shade_pbr(input, front, vec3<f32>(1.0));
}

@fragment
fn fs_pbr_textured(input: PbrVertex, @builtin(front_facing) front: bool) -> @location(0) vec4<f32> {
    let sampled_base = textureSample(pbr_image, pbr_sampler, input.uv).rgb;
    return shade_pbr(input, front, sampled_base);
}

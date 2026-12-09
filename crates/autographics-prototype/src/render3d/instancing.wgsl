struct Camera {
    vp: mat4x4<f32>,
};

struct Light {
    dir: vec4<f32>,
    color_energy: vec4<f32>,
    ambient: vec4<f32>,
};

struct GpuInstance {
    model: mat4x4<f32>,
    color: vec4<f32>,
};

@group(0) @binding(0) var<uniform> camera: Camera;
@group(0) @binding(1) var<uniform> light: Light;
@group(0) @binding(2) var<storage, read> instances: array<GpuInstance>;

@group(1) @binding(0) var mesh_tex: texture_2d<f32>;
@group(1) @binding(1) var mesh_sampler: sampler;

struct VertexOut {
    @builtin(position) clip: vec4<f32>,
    @location(0) normal: vec3<f32>,
    @location(1) color: vec4<f32>,
    @location(2) uv: vec2<f32>,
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

fn instanced_vertex(
    ii: u32,
    position: vec3<f32>,
    normal: vec3<f32>,
    vert_color: vec4<f32>,
    uv: vec2<f32>,
) -> VertexOut {
    let inst = instances[ii];
    let world = inst.model * vec4<f32>(position, 1.0);
    return VertexOut(
        camera.vp * world,
        transform_normal(inst.model, normal),
        inst.color * vert_color,
        uv,
    );
}

@vertex
fn vs_plain(
    @builtin(instance_index) ii: u32,
    @location(0) position: vec3<f32>,
    @location(1) normal: vec3<f32>,
    @location(2) vert_color: vec4<f32>,
) -> VertexOut {
    return instanced_vertex(ii, position, normal, vert_color, vec2<f32>(0.0));
}

@vertex
fn vs_textured(
    @builtin(instance_index) ii: u32,
    @location(0) position: vec3<f32>,
    @location(1) normal: vec3<f32>,
    @location(2) vert_color: vec4<f32>,
    @location(3) uv: vec2<f32>,
) -> VertexOut {
    return instanced_vertex(ii, position, normal, vert_color, uv);
}

fn shade(in: VertexOut, front: bool, texel: vec3<f32>) -> vec4<f32> {
    let n = safe_unit(in.normal) * select(-1.0, 1.0, front);
    let l = safe_unit(light.dir.xyz);
    let ndotl = max(dot(n, l), 0.0);
    let base = in.color.rgb * texel;
    let lit = base * (light.ambient.rgb + light.color_energy.rgb * (light.color_energy.a * ndotl));
    return vec4<f32>(lit, in.color.a);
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

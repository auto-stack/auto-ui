// W3-4 3D Gaussian Splatting: instanced screen-space ellipse draw sharing
// the opaque scene Depth32Float depth buffer (2 vertex storage buffers <= 4 limit).

struct ProjectedSplat {
    center_depth_alpha: vec4<f32>,
    conic_radius: vec4<f32>,
    quad_extents: vec4<f32>,
    color_rgba: vec4<f32>,
};

struct SortPair {
    key: u32,
    index: u32,
};

@group(0) @binding(0) var<storage, read> projected: array<ProjectedSplat>;
@group(0) @binding(1) var<storage, read> pairs_sorted: array<SortPair>;

struct VsOut {
    @builtin(position) clip_pos: vec4<f32>,
    @location(0) delta_px: vec2<f32>,
    @location(1) conic: vec3<f32>,
    @location(2) color_alpha: vec4<f32>,
};

@vertex
fn vs_main(
    @builtin(vertex_index) vid: u32,
    @builtin(instance_index) iid: u32,
) -> VsOut {
    let splat_id = pairs_sorted[iid].index;
    let s = projected[splat_id];

    var out: VsOut;
    if s.quad_extents.x <= 0.0 || s.quad_extents.y <= 0.0 || s.color_rgba.a < 0.5 {
        out.clip_pos = vec4<f32>(0.0, 0.0, 2.0, 1.0);
        out.delta_px = vec2<f32>(0.0);
        out.conic = vec3<f32>(0.0);
        out.color_alpha = vec4<f32>(0.0);
        return out;
    }

    var corner = vec2<f32>(0.0);
    switch vid {
        case 0u: { corner = vec2<f32>(-1.0, -1.0); }
        case 1u: { corner = vec2<f32>( 1.0, -1.0); }
        case 2u: { corner = vec2<f32>( 1.0,  1.0); }
        case 3u: { corner = vec2<f32>(-1.0, -1.0); }
        case 4u: { corner = vec2<f32>( 1.0,  1.0); }
        default: { corner = vec2<f32>(-1.0,  1.0); }
    }

    let pos_ndc = s.center_depth_alpha.xy + corner * s.quad_extents.xy;
    out.clip_pos = vec4<f32>(pos_ndc, s.center_depth_alpha.z, 1.0);
    out.delta_px = corner * s.conic_radius.w;
    out.conic = s.conic_radius.xyz;
    out.color_alpha = vec4<f32>(s.color_rgba.rgb, s.center_depth_alpha.w);
    return out;
}

@fragment
fn fs_main(in: VsOut) -> @location(0) vec4<f32> {
    let d = in.delta_px;
    let power = -0.5 * (
        in.conic.x * d.x * d.x
        + 2.0 * in.conic.y * d.x * d.y
        + in.conic.z * d.y * d.y
    );
    if power > 0.0 {
        discard;
    }
    let alpha = min(0.99, in.color_alpha.a * exp(power));
    if alpha < (1.0 / 255.0) {
        discard;
    }
    return vec4<f32>(in.color_alpha.rgb, alpha);
}

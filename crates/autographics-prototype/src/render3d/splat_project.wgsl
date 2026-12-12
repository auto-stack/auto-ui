// W3-4 3D Gaussian Splatting: compute frustum culling, 2D covariance EWA projection,
// and initial 16-bit back-to-front depth sort pairs (3 storage buffers <= 4 limit).

struct ProjectParams {
    view_proj: mat4x4<f32>,
    model_mat: mat4x4<f32>,
    // xy = (width, height), z = splat_scale, w = opacity_scale
    viewport: vec4<f32>,
    // x = count
    counts: vec4<u32>,
};

struct RawSplat {
    pos_opacity: vec4<f32>,
    scale_pad: vec4<f32>,
    quat: vec4<f32>,
    color_pad: vec4<f32>,
};

struct ProjectedSplat {
    // xy = center NDC, z = NDC depth [0..1], w = alpha
    center_depth_alpha: vec4<f32>,
    // xyz = conic (inv_00, inv_01, inv_11), w = radius_px
    conic_radius: vec4<f32>,
    // xy = NDC half-extents (0,0 if culled)
    quad_extents: vec4<f32>,
    // rgb = linear color, a = valid flag (1.0 or 0.0)
    color_rgba: vec4<f32>,
};

struct SortPair {
    key: u32,
    index: u32,
};

@group(0) @binding(0) var<uniform> params: ProjectParams;
@group(0) @binding(1) var<storage, read> raw_splats: array<RawSplat>;
@group(0) @binding(2) var<storage, read_write> projected: array<ProjectedSplat>;
@group(0) @binding(3) var<storage, read_write> pairs_a: array<SortPair>;

fn quat_to_mat3(q: vec4<f32>) -> mat3x3<f32> {
    let x = q.x;
    let y = q.y;
    let z = q.z;
    let w = q.w;
    let xx = x * x;
    let yy = y * y;
    let zz = z * z;
    let xy = x * y;
    let xz = x * z;
    let yz = y * z;
    let wx = w * x;
    let wy = w * y;
    let wz = w * z;
    return mat3x3<f32>(
        vec3<f32>(1.0 - 2.0 * (yy + zz), 2.0 * (xy + wz), 2.0 * (xz - wy)),
        vec3<f32>(2.0 * (xy - wz), 1.0 - 2.0 * (xx + zz), 2.0 * (yz + wx)),
        vec3<f32>(2.0 * (xz + wy), 2.0 * (yz - wx), 1.0 - 2.0 * (xx + yy)),
    );
}

@compute @workgroup_size(64)
fn cs_project(@builtin(global_invocation_id) gid: vec3<u32>) {
    let idx = gid.x;
    if idx >= params.counts.x {
        return;
    }

    let raw = raw_splats[idx];
    let local_pos = raw.pos_opacity.xyz;
    let alpha = clamp(raw.pos_opacity.w * params.viewport.w, 0.0, 1.0);
    let world_pos = (params.model_mat * vec4<f32>(local_pos, 1.0)).xyz;
    let clip = params.view_proj * vec4<f32>(world_pos, 1.0);

    var culled = ProjectedSplat(
        vec4<f32>(0.0),
        vec4<f32>(0.0),
        vec4<f32>(0.0),
        vec4<f32>(0.0),
    );

    if clip.w <= 0.01 || alpha <= (1.0 / 255.0) {
        projected[idx] = culled;
        pairs_a[idx] = SortPair(0u, idx);
        return;
    }

    let ndc = clip.xyz / clip.w;
    if abs(ndc.x) > 1.35 || abs(ndc.y) > 1.35 || ndc.z < 0.0 || ndc.z > 1.0 {
        projected[idx] = culled;
        pairs_a[idx] = SortPair(0u, idx);
        return;
    }

    let s = raw.scale_pad.xyz * max(params.viewport.z, 0.001);
    let rot = quat_to_mat3(normalize(raw.quat));
    let m3 = mat3x3<f32>(
        params.model_mat[0].xyz,
        params.model_mat[1].xyz,
        params.model_mat[2].xyz,
    );
    let r_scaled = mat3x3<f32>(
        rot[0] * s.x,
        rot[1] * s.y,
        rot[2] * s.z,
    );
    let world_basis = m3 * r_scaled;

    // Exact EWA Jacobian in pixel space from clip projection rows (handles both
    // perspective and orthographic projections identically).
    let vp = params.view_proj;
    let row0 = vec3<f32>(vp[0][0], vp[1][0], vp[2][0]);
    let row1 = vec3<f32>(vp[0][1], vp[1][1], vp[2][1]);
    let row3 = vec3<f32>(vp[0][3], vp[1][3], vp[2][3]);

    let inv_w = 1.0 / clip.w;
    let j0 = ((0.5 * params.viewport.x) * inv_w) * (row0 - ndc.x * row3);
    let j1 = ((0.5 * params.viewport.y) * inv_w) * (row1 - ndc.y * row3);

    var cov00 = 0.35;
    var cov01 = 0.0;
    var cov11 = 0.35;
    for (var k = 0u; k < 3u; k = k + 1u) {
        let col = world_basis[k];
        let sx = dot(j0, col);
        let sy = dot(j1, col);
        cov00 = cov00 + sx * sx;
        cov01 = cov01 + sx * sy;
        cov11 = cov11 + sy * sy;
    }

    let det = cov00 * cov11 - cov01 * cov01;
    if det <= 1e-6 {
        projected[idx] = culled;
        pairs_a[idx] = SortPair(0u, idx);
        return;
    }

    let inv_det = 1.0 / det;
    let conic = vec3<f32>(cov11 * inv_det, -cov01 * inv_det, cov00 * inv_det);

    let mid = 0.5 * (cov00 + cov11);
    let disc = sqrt(max(0.05, mid * mid - det));
    let lambda_max = max(mid + disc, 0.25);
    let radius_px = min(ceil(3.0 * sqrt(lambda_max)), 384.0);

    let ext_ndc = vec2<f32>(
        radius_px * (2.0 / max(params.viewport.x, 1.0)),
        radius_px * (2.0 / max(params.viewport.y, 1.0)),
    );

    // Ascending sort key = inverted depth so farther splats (ndc.z near 1) draw FIRST
    // and nearer splats (ndc.z near 0) draw LAST under alpha blending.
    let key = u32(clamp((1.0 - clamp(ndc.z, 0.0, 1.0)) * 65535.0, 0.0, 65535.0));

    projected[idx] = ProjectedSplat(
        vec4<f32>(ndc.x, ndc.y, ndc.z, alpha),
        vec4<f32>(conic.x, conic.y, conic.z, radius_px),
        vec4<f32>(ext_ndc.x, ext_ndc.y, 0.0, 0.0),
        vec4<f32>(raw.color_pad.rgb, 1.0),
    );
    pairs_a[idx] = SortPair(key, idx);
}

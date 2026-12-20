@group(0) @binding(2) var<storage, read> deform_vertices: array<vec4<f32>>;
@group(0) @binding(3) var<storage, read> deform_poses: array<vec4<f32>>;

struct DeformedVertex {
    position: vec3<f32>,
    normal: vec3<f32>,
};

fn deform_vertex(draw: u32, vertex: u32, local: DeformedVertex) -> DeformedVertex {
    let descriptor = vec4<u32>(deform_poses[draw]);
    let counts = descriptor.zw;
    // Row 0 is the header, 1..7 hold 28 morph weights, then two dynamic
    // intervals. These vertices were simulated in the posed mesh frame.
    for (var slot = 0u; slot < 2u; slot++) {
        let patch_info = vec3<u32>(deform_poses[draw+8u+slot].xyz);
        if vertex >= patch_info.x && vertex - patch_info.x < patch_info.y {
            let addr = patch_info.z + (vertex - patch_info.x) * 2u;
            return DeformedVertex(deform_poses[addr].xyz, deform_poses[addr+1u].xyz);
        }
    }
    let sparse = counts.y > 3u;
    let first = descriptor.x + vertex * select(2u + counts.y * 2u, 3u, sparse);
    var result = local;
    if sparse {
        let span = vec2<u32>(deform_vertices[first + 2u].xy);
        for (var i = 0u; i < span.y; i++) {
            let index = span.x + i * 2u;
            let dp = deform_vertices[index];
            let morph = u32(dp.w);
            let weight = deform_poses[draw + 1u + morph / 4u][morph % 4u];
            result.position += weight * dp.xyz;
            result.normal += weight * deform_vertices[index + 1u].xyz;
        }
    } else {
        for (var morph = 0u; morph < counts.y; morph++) {
            let weight = deform_poses[draw + 1u + morph / 4u][morph % 4u];
            result.position += weight * deform_vertices[first + 2u + morph * 2u].xyz;
            result.normal += weight * deform_vertices[first + 3u + morph * 2u].xyz;
        }
    }
    if counts.x > 0u {
        let indices = vec4<u32>(deform_vertices[first]);
        let weights = deform_vertices[first + 1u];
        var pose = mat4x4<f32>();
        for (var influence = 0u; influence < 4u; influence++) {
            let index = min(indices[influence], counts.x - 1u);
            let first = descriptor.y + index * 4u;
            let joint = mat4x4<f32>(deform_poses[first], deform_poses[first + 1u],
                deform_poses[first + 2u], deform_poses[first + 3u]);
            pose += weights[influence] * joint;
        }
        result.position = (pose * vec4<f32>(result.position, 1.0)).xyz;
        result.normal = transform_normal(pose, result.normal);
    }
    return result;
}

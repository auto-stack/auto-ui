@group(0) @binding(2) var<storage, read> deform_vertices: array<vec4<f32>>;
@group(0) @binding(3) var<storage, read> deform_poses: array<vec4<f32>>;

struct DeformedVertex {
    position: vec3<f32>,
    normal: vec3<f32>,
};

fn deform_vertex(draw: u32, vertex: u32, local: DeformedVertex) -> DeformedVertex {
    let descriptor = vec4<u32>(deform_poses[draw]);
    let counts = descriptor.zw;
    let first = descriptor.x + vertex * (2u + counts.y * 2u);
    var result = local;
    for (var morph = 0u; morph < counts.y; morph++) {
        let weight = deform_poses[draw + 1u + morph / 4u][morph % 4u];
        result.position += weight * deform_vertices[first + 2u + morph * 2u].xyz;
        result.normal += weight * deform_vertices[first + 3u + morph * 2u].xyz;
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

// The projection scales the right and up rows of the view matrix without rotating them.
fn particle_billboard(vp: mat4x4<f32>, model: mat4x4<f32>, corner: vec2<f32>) -> vec4<f32> {
    let right = safe_unit(vec3<f32>(vp[0].x, vp[1].x, vp[2].x));
    let up = safe_unit(vec3<f32>(vp[0].y, vp[1].y, vp[2].y));
    let position = model[3].xyz + right * (corner.x * model[0].x)
        + up * (corner.y * model[1].y);
    return vec4<f32>(position, 1.0);
}

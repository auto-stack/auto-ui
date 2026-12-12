struct Globals {
    transform: mat4x4<f32>,
}

@group(0) @binding(0) var<uniform> globals: Globals;

// Keep raster sample coverage stable across occlusion changes. The
// half-open physical layer clip is independent of the cached mesh.
fn outside_clip(pixel: vec2<f32>, clip: vec4<f32>) -> bool {
    return any(pixel < clip.xy) || any(pixel >= clip.zw);
}

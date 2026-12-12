struct SolidVertexInput {
    @location(7) clip: vec4<f32>,
    @location(8) offset: vec2<f32>,
    @location(0) position: vec2<f32>,
    @location(1) color: vec4<f32>,
}

struct SolidVertexOutput {
    @location(7) @interpolate(flat) clip: vec4<f32>,
    @builtin(position) position: vec4<f32>,
    @location(0) color: vec4<f32>,
}

@vertex
fn solid_vs_main(input: SolidVertexInput) -> SolidVertexOutput {
    var out: SolidVertexOutput;

    out.color = premultiply(input.color);
    out.position = globals.transform * vec4<f32>(input.position, 0.0, 1.0) + vec4<f32>(input.offset, 0.0, 0.0);
    out.clip = input.clip;

    return out;
}

@fragment
fn solid_fs_main(input: SolidVertexOutput) -> @location(0) vec4<f32> {
    if outside_clip(input.position.xy, input.clip) { discard; }
    return input.color;
}

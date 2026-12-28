//! Project-independent startup art. Keep the two pipelines and the ASCII
//! atlas alive across redraws and resizes, then drop them on handoff.

use agp::core::Color;
use agp::render2d::TextRenderer;
use agp::renderer::{GpuDevice, RenderOutcome, WindowTarget};
use iced_wgpu::wgpu;

const FONT: &[u8] =
    include_bytes!("../../../../auto-ui-runtime/src/ui/iced/assets/Inter-Medium.ttf");
const HALF_BAR: f32 = 180.0;

pub(super) struct LoadingView {
    background: wgpu::RenderPipeline,
    params: wgpu::Buffer,
    group: wgpu::BindGroup,
    text: TextRenderer,
}

impl LoadingView {
    pub(super) fn new(gpu: &GpuDevice, target: &WindowTarget) -> Result<Self, String> {
        let device = gpu.device();
        let format = target.format();
        let label = Some("AGE 2D startup");
        device.push_error_scope(wgpu::ErrorFilter::Validation);
        let shader = device.create_shader_module(wgpu::ShaderModuleDescriptor {
            label,
            source: wgpu::ShaderSource::Wgsl(ART.into()),
        });
        let background = device.create_render_pipeline(&wgpu::RenderPipelineDescriptor {
            label,
            layout: None,
            vertex: wgpu::VertexState {
                module: &shader,
                entry_point: Some("vertex"),
                compilation_options: Default::default(),
                buffers: &[],
            },
            fragment: Some(wgpu::FragmentState {
                module: &shader,
                entry_point: Some("fragment"),
                compilation_options: Default::default(),
                targets: &[Some(format.into())],
            }),
            primitive: Default::default(),
            depth_stencil: None,
            multisample: Default::default(),
            multiview: None,
            cache: None,
        });
        if let Some(error) = iced::futures::executor::block_on(device.pop_error_scope()) {
            return Err(format!("loading screen pipeline: {error}"));
        }
        let params = device.create_buffer(&wgpu::BufferDescriptor {
            label,
            size: 32,
            usage: wgpu::BufferUsages::UNIFORM | wgpu::BufferUsages::COPY_DST,
            mapped_at_creation: false,
        });
        let group = device.create_bind_group(&wgpu::BindGroupDescriptor {
            label,
            layout: &background.get_bind_group_layout(0),
            entries: &[wgpu::BindGroupEntry {
                binding: 0,
                resource: params.as_entire_binding(),
            }],
        });
        let alphabet: String = (' '..='~').collect();
        let text = TextRenderer::new_checked(gpu, format, FONT, 36.0, &alphabet)
            .map_err(|e| format!("loading screen font: {e}"))?;
        Ok(Self {
            background,
            params,
            group,
            text,
        })
    }

    pub(super) fn present(
        &mut self,
        gpu: &GpuDevice,
        target: &mut WindowTarget,
        size: [u32; 2],
        stage: &str,
        percent: u8,
        elapsed: f32,
    ) -> Result<bool, String> {
        if size.contains(&0) || target.is_minimized() {
            return Ok(false);
        }
        let [w, h] = size.map(|n| n as f32);
        let scale = (w / 960.0)
            .min(h / 540.0)
            .clamp(0.95, 2.25)
            .min(w / 410.0)
            .min(h / 290.0);
        let percent = percent.min(100);
        let srgb = target.format().is_srgb();
        // Only the floating tile moves with time. Both the bar and the
        // number show the same completed milestone, even during a long wait.
        let values = [
            w,
            h,
            scale,
            percent as f32 * 0.01,
            (elapsed * 2.8).sin() * 2.5,
            HALF_BAR,
            u8::from(srgb) as f32,
            0.0,
        ];
        let mut bytes = [0; 32];
        for (dst, v) in bytes.chunks_exact_mut(4).zip(values) {
            dst.copy_from_slice(&v.to_ne_bytes());
        }
        gpu.queue().write_buffer(&self.params, 0, &bytes);

        // Coordinates are in design pixels around the center of the client area.
        let mut glyphs = Vec::new();
        let mut label = |s: &str, x: f32, y: f32, px: f32, color: Color| {
            let ratio = px / self.text.font_size();
            for mut glyph in self.text.layout(s, 0.0, 0.0, color) {
                let [gx, gy, gw, gh] = glyph.dst;
                glyph.dst = [x + gx * ratio, y + gy * ratio, gw * ratio, gh * ratio];
                glyphs.push(glyph);
            }
        };
        let white = Color::rgb(0.88, 0.97, 1.0);
        let mint = Color::rgb(0.13, 0.86, 0.72);
        let title_x = -self.text.measure("AGE 2D") * 0.5;
        label("AGE", title_x, -6.0, 36.0, white);
        label("2D", title_x + self.text.measure("AGE "), -6.0, 36.0, mint);
        let n = format!("{percent}%");
        let right = HALF_BAR - self.text.measure(&n) * 0.5;
        let fit = (right + HALF_BAR - 18.0) / self.text.measure(stage).max(1.0);
        label(stage, -HALF_BAR, 74.0, 18.0_f32.min(36.0 * fit), white);
        label(&n, right, 74.0, 18.0, mint);
        let (x, y) = (0.5 * w / scale, 0.5 * h / scale);
        self.text.set_ortho_camera(gpu, -x, x, y, -y);

        let result = target
            .present_frame(gpu, |view| {
                let mut encoder = gpu.device().create_command_encoder(&Default::default());
                {
                    let mut pass = encoder.begin_render_pass(&wgpu::RenderPassDescriptor {
                        label: Some("AGE 2D startup"),
                        color_attachments: &[Some(wgpu::RenderPassColorAttachment {
                            view,
                            depth_slice: None,
                            resolve_target: None,
                            ops: wgpu::Operations {
                                load: wgpu::LoadOp::Clear(wgpu::Color::BLACK),
                                store: wgpu::StoreOp::Store,
                            },
                        })],
                        ..Default::default()
                    });
                    pass.set_pipeline(&self.background);
                    pass.set_bind_group(0, &self.group, &[]);
                    pass.draw(0..3, 0..1);
                }
                gpu.queue().submit([encoder.finish()]);
                self.text.render(gpu, view, &glyphs);
            })
            .map_err(|e| format!("present loading screen: {e}"))?;
        Ok(result == RenderOutcome::Presented)
    }
}

const ART: &str = r#"
struct Params {
    size: vec2f, scale: f32, progress: f32,
    lift: f32, half_bar: f32, srgb: f32, padding: f32,
}
@group(0) @binding(0) var<uniform> u: Params;

@vertex fn vertex(@builtin(vertex_index) index: u32) -> @builtin(position) vec4f {
    let uv = vec2f(f32((index << 1u) & 2u), f32(index & 2u));
    return vec4f(uv * 2.0 - 1.0, 0.0, 1.0);
}

fn coverage(distance_px: f32) -> f32 {
    return clamp(0.5 - distance_px * u.scale, 0.0, 1.0);
}

// An isometric plate, with a darker bevel on each of the two visible sides.
fn plate(base: vec3f, p: vec2f, radius: f32, ink: vec3f) -> vec3f {
    let dx = abs(p.x) - radius;
    let face = 0.5 * dx + abs(p.y);
    let rim = max(dx, max(0.5 * dx - p.y, 0.5 * dx + p.y - 5.0));
    let edge = mix(base, ink * select(0.52, 0.72, p.x < 0.0), coverage(rim));
    return mix(edge, ink * (1.0 - 0.12 * p.x / radius), coverage(face));
}

@fragment fn fragment(@builtin(position) frag: vec4f) -> @location(0) vec4f {
    let p = (frag.xy - 0.5 * u.size) / u.scale;
    let logo = p + vec2f(0.0, 79.0);
    let q = logo / vec2f(365.0, 230.0);
    let halo = exp(-dot(q, q));
    var color = vec3f(0.030, 0.054, 0.087) + vec3f(0.024, 0.086, 0.098) * halo;

    // Faint drafting grid, fading away before the status line.
    let grid = abs(fract((logo.y + vec2f(0.5, -0.5) * logo.x) / 32.0 + 0.5) - 0.5) * 32.0;
    let lines = coverage(min(grid.x, grid.y) - 0.45);
    let dots = coverage(length(grid) - 1.25);
    color += vec3f(0.16, 0.36, 0.38) * (0.10 * lines + 0.26 * dots)
        * halo * (1.0 - smoothstep(-40.0, 48.0, p.y));
    if (abs(logo.x) < 62.0 && abs(logo.y) < 62.0) {
        color = plate(color, logo - vec2f(0.0, 24.0), 55.0, vec3f(0.12, 0.37, 0.56));
        color = plate(color, logo - vec2f(0.0, 12.0), 55.0, vec3f(0.11, 0.65, 0.74));
        color = plate(color, logo + vec2f(29.0, 0.0), 26.5, vec3f(0.60, 0.99, 0.89));
        color = plate(color, logo - vec2f(29.0, 0.0), 26.5, vec3f(0.32, 0.92, 0.85));
        color = plate(color, logo - vec2f(0.0, 14.5), 26.5, vec3f(0.21, 0.81, 0.78));
        color = plate(color, logo + vec2f(0.0, 25.0 + u.lift), 26.5, vec3f(1.0, 0.76, 0.38));
    }

    let bar = vec2f(p.x, p.y - 111.0);
    let track = length(vec2f(max(abs(bar.x) - u.half_bar + 2.5, 0.0), bar.y)) - 2.5;
    let fraction = clamp(0.5 + bar.x / (2.0 * u.half_bar), 0.0, 1.0);
    let fill = mix(vec3f(0.12, 0.71, 0.79), vec3f(0.45, 0.98, 0.80), fraction);
    let ink = select(vec3f(0.15, 0.23, 0.29), fill, fraction < u.progress || u.progress == 1.0);
    color = mix(color, ink, coverage(track));
    if (u.srgb > 0.5) {
        color = select(color / 12.92, pow((color + 0.055) / 1.055, vec3f(2.4)), color > vec3f(0.04045));
    }
    return vec4f(color, 1.0);
}
"#;

//! Live interactive Studio 3.0 workbench renderer & pointer/keyboard controller (`W2D-17`).
//!
//! Composites [`IcedSurface`] top workbench chrome (`0..chrome_height`) above a live
//! `wgpu` 2D TileMap + baked-shape + Scene2D Gizmo viewport (`chrome_height..height`),
//! shared identically between the interactive `age-2d-studio --window` desktop app
//! and deterministic headless verification scripts.

use std::borrow::Cow;

use agp::host::iced_surface::IcedSurface;
use agp::render2d::primitives2d::{Line2d, Polygon2d, Vector2dPipeline};
use agp::render2d::tilemap_v2::{TileMapV2Camera, TileMapV2Renderer, DEFAULT_TILEMAP_V2_CAPACITY};
use agp::render2d::TileCellV2;
use agp::renderer::capture::capture_png;
use agp::renderer::target::OffscreenTarget;
use agp::renderer::GpuDevice;
use iced_wgpu::core::{mouse, Event, Point, Size};
use iced_wgpu::wgpu;

use super::scene_editor::Gizmo2dMode;
use super::session::Studio2dSession;
use super::studio_ui::StudioToolMode;

pub const DEFAULT_STUDIO_CHROME_HEIGHT: u32 = 150;

/// Interactive compositor + pointer/keyboard bridge for [`Studio2dSession`].
pub struct Studio2dWorkbench {
    pub chrome_height: u32,
    width: u32,
    height: u32,
    iced_surface: Option<IcedSurface>,
    canvas_target: Option<OffscreenTarget>,
    tilemap_renderer: Option<TileMapV2Renderer>,
    registered_atlas_count: usize,
    vector_pipeline: Option<Vector2dPipeline>,
    blit_pipeline: Option<StudioSplitBlit>,
    blit_format: Option<wgpu::TextureFormat>,
    pub cursor_px: [f32; 2],
    left_down: bool,
    middle_down: bool,
    last_pan_px: Option<[f32; 2]>,
    pending_iced_events: Vec<Event>,
}

impl Default for Studio2dWorkbench {
    fn default() -> Self {
        Self::new()
    }
}

impl Studio2dWorkbench {
    pub fn new() -> Self {
        Self {
            chrome_height: DEFAULT_STUDIO_CHROME_HEIGHT,
            width: 1024,
            height: 640,
            iced_surface: None,
            canvas_target: None,
            tilemap_renderer: None,
            registered_atlas_count: 0,
            vector_pipeline: None,
            blit_pipeline: None,
            blit_format: None,
            cursor_px: [0.0, 0.0],
            left_down: false,
            middle_down: false,
            last_pan_px: None,
            pending_iced_events: Vec::new(),
        }
    }

    pub fn invalidate_atlases(&mut self) {
        self.tilemap_renderer = None;
        self.registered_atlas_count = 0;
    }

    pub fn active_camera_rect(&self, session: &Studio2dSession) -> [f32; 4] {
        let zoom = session.scene_editor.viewport_zoom.max(0.1);
        let pan = session.scene_editor.viewport_pan;
        let base_w = session.camera[2].max(1.0);
        let base_h = session.camera[3].max(1.0);
        let w = base_w / zoom;
        let h = base_h / zoom;
        let cx = session.camera[0] + base_w * 0.5 + pan[0];
        let cy = session.camera[1] + base_h * 0.5 + pan[1];
        [cx - w * 0.5, cy - h * 0.5, w, h]
    }

    /// Converts window pixel coordinates into world coordinates when inside the canvas pane.
    pub fn canvas_px_to_world(&self, session: &Studio2dSession, px: [f32; 2]) -> Option<[f32; 2]> {
        let ch = self.chrome_height as f32;
        if px[1] < ch {
            return None;
        }
        let cw = (self.width as f32).max(1.0);
        let canvas_h = (self.height.saturating_sub(self.chrome_height).max(1)) as f32;
        let u = (px[0] / cw).clamp(0.0, 1.0);
        let v = ((px[1] - ch) / canvas_h).clamp(0.0, 1.0);
        let cam = self.active_camera_rect(session);
        Some([cam[0] + u * cam[2], cam[1] + v * cam[3]])
    }

    pub fn on_cursor_moved(&mut self, session: &mut Studio2dSession, x: f32, y: f32) {
        self.cursor_px = [x, y];
        let ch = self.chrome_height as f32;
        if y < ch {
            self.pending_iced_events
                .push(Event::Mouse(mouse::Event::CursorMoved {
                    position: Point::new(x, y),
                }));
        }

        if let Some(wp) = self.canvas_px_to_world(session, [x, y]) {
            session.ui.cursor_world = wp;
        }

        if self.middle_down {
            if let Some(prev) = self.last_pan_px {
                let cam = self.active_camera_rect(session);
                let cw = (self.width as f32).max(1.0);
                let canvas_h = (self.height.saturating_sub(self.chrome_height).max(1)) as f32;
                let dx_w = (x - prev[0]) / cw * cam[2];
                let dy_w = (y - prev[1]) / canvas_h * cam[3];
                session.scene_editor.viewport_pan[0] -= dx_w;
                session.scene_editor.viewport_pan[1] -= dy_w;
            }
            self.last_pan_px = Some([x, y]);
            return;
        }

        if self.left_down {
            if let Some(wp) = self.canvas_px_to_world(session, [x, y]) {
                match session.ui.tool {
                    StudioToolMode::SelectGizmo => {
                        let _ = session.scene_editor.update_gizmo_drag(wp);
                    }
                    StudioToolMode::PaintTile => {
                        let _ = session.map_editor.paint_tile(
                            0,
                            wp[0].floor() as i32,
                            wp[1].floor() as i32,
                            TileCellV2::new(session.ui.selected_tile_id.max(1)),
                        );
                    }
                    StudioToolMode::EraseTile => {
                        let _ = session.map_editor.erase_tile(
                            0,
                            wp[0].floor() as i32,
                            wp[1].floor() as i32,
                        );
                    }
                }
            }
        }
    }

    pub fn on_mouse_button(
        &mut self,
        session: &mut Studio2dSession,
        left: bool,
        middle: bool,
        pressed: bool,
    ) {
        let [x, y] = self.cursor_px;
        let ch = self.chrome_height as f32;

        if middle {
            self.middle_down = pressed;
            self.last_pan_px = if pressed { Some([x, y]) } else { None };
            return;
        }

        if left {
            self.left_down = pressed;
            if y < ch {
                let btn = mouse::Button::Left;
                let ev = if pressed {
                    mouse::Event::ButtonPressed(btn)
                } else {
                    mouse::Event::ButtonReleased(btn)
                };
                self.pending_iced_events.push(Event::Mouse(ev));
                return;
            }

            let Some(wp) = self.canvas_px_to_world(session, [x, y]) else {
                return;
            };
            session.ui.cursor_world = wp;
            match session.ui.tool {
                StudioToolMode::SelectGizmo => {
                    if pressed {
                        if session.scene_editor.pick_node_at(wp, 0.85).is_some() {
                            let _ = session.scene_editor.begin_gizmo_drag(wp);
                        }
                    } else {
                        let _ = session.scene_editor.end_gizmo_drag();
                    }
                }
                StudioToolMode::PaintTile => {
                    if pressed {
                        let _ = session.map_editor.paint_tile(
                            0,
                            wp[0].floor() as i32,
                            wp[1].floor() as i32,
                            TileCellV2::new(session.ui.selected_tile_id.max(1)),
                        );
                    }
                }
                StudioToolMode::EraseTile => {
                    if pressed {
                        let _ = session.map_editor.erase_tile(
                            0,
                            wp[0].floor() as i32,
                            wp[1].floor() as i32,
                        );
                    }
                }
            }
        }
    }

    pub fn on_mouse_wheel(&mut self, session: &mut Studio2dSession, delta_y: f32) {
        let factor = (1.0 + delta_y * 0.12).clamp(0.5, 2.0);
        session.scene_editor.viewport_zoom =
            (session.scene_editor.viewport_zoom * factor).clamp(0.25, 4.0);
    }

    pub fn on_key_pressed(&mut self, session: &mut Studio2dSession, key: &str, ctrl: bool) {
        if ctrl {
            match key {
                "KeyZ" => {
                    session.scene_editor.undo();
                    session.map_editor.undo();
                    return;
                }
                "KeyY" => {
                    session.scene_editor.redo();
                    session.map_editor.redo();
                    return;
                }
                "KeyS" => {
                    let _ = session.apply_ui_msg(super::studio_ui::StudioUiMsg::Save);
                    return;
                }
                _ => {}
            }
        }
        match key {
            "KeyV" => session.ui.tool = StudioToolMode::SelectGizmo,
            "KeyB" => session.ui.tool = StudioToolMode::PaintTile,
            "KeyX" => session.ui.tool = StudioToolMode::EraseTile,
            "KeyW" => session.scene_editor.set_gizmo_mode(Gizmo2dMode::Translate),
            "KeyE" => session.scene_editor.set_gizmo_mode(Gizmo2dMode::Rotate),
            "KeyR" => session.scene_editor.set_gizmo_mode(Gizmo2dMode::Scale),
            _ => {}
        }
    }

    fn ensure_targets(
        &mut self,
        gpu: &GpuDevice,
        width: u32,
        height: u32,
    ) -> Result<(u32, u32), String> {
        let w = width.max(320);
        let h = height.max(self.chrome_height + 120);
        let canvas_h = h.saturating_sub(self.chrome_height).max(64);
        self.width = w;
        self.height = h;

        let chrome_sz = Size::new(w as f32, self.chrome_height as f32);
        match &mut self.iced_surface {
            Some(s) => {
                let (pw, ph) = s.physical_size();
                if pw != w || ph != self.chrome_height {
                    s.resize(gpu, chrome_sz)
                        .map_err(|e| format!("IcedSurface::resize: {e}"))?;
                }
            }
            None => {
                self.iced_surface = Some(
                    IcedSurface::new(gpu, chrome_sz, 1.0)
                        .map_err(|e| format!("IcedSurface::new: {e}"))?,
                );
            }
        }

        let need_canvas = match &self.canvas_target {
            Some(t) => t.width != w || t.height != canvas_h || !t.is_sampled(),
            None => true,
        };
        if need_canvas {
            self.canvas_target = Some(
                OffscreenTarget::new_sampled(gpu, w, canvas_h)
                    .map_err(|e| format!("canvas OffscreenTarget: {e}"))?,
            );
        }
        Ok((w, canvas_h))
    }

    pub fn render_to_view(
        &mut self,
        gpu: &GpuDevice,
        session: &mut Studio2dSession,
        dest_format: wgpu::TextureFormat,
        dest_view: &wgpu::TextureView,
        width: u32,
        height: u32,
    ) -> Result<(), String> {
        let (w, _canvas_h) = self.ensure_targets(gpu, width, height)?;
        session.sync_ui();

        let ch = self.chrome_height as f32;
        let cursor = if self.cursor_px[1] < ch {
            mouse::Cursor::Available(Point::new(self.cursor_px[0], self.cursor_px[1]))
        } else {
            mouse::Cursor::Unavailable
        };
        let events = std::mem::take(&mut self.pending_iced_events);
        let msgs = {
            let surf = self.iced_surface.as_mut().expect("iced_surface ensured");
            surf.frame(&mut session.ui, &events, cursor)
        };
        for m in msgs {
            let _ = session.apply_ui_msg_side_effects(m);
        }
        if !matches!(session.ui.tool, StudioToolMode::SelectGizmo) {
            // Keep UI reflects latest tool after Iced frame
            session.sync_ui();
        }

        // Render live TileMapV2 + interactive gizmo/grid overlay into `canvas_target`
        let cam_rect = self.active_camera_rect(session);
        let atlas_count = session.ts_editor.tileset.atlases().len();
        if self.tilemap_renderer.is_none() || self.registered_atlas_count != atlas_count {
            let mut tr =
                TileMapV2Renderer::new(gpu, OffscreenTarget::FORMAT, DEFAULT_TILEMAP_V2_CAPACITY)?;
            if atlas_count > 0 {
                let _ = tr.register_tileset_atlases(gpu, &session.work_dir, &session.ts_editor.tileset);
            }
            self.tilemap_renderer = Some(tr);
            self.registered_atlas_count = atlas_count;
        }
        let cam = TileMapV2Camera {
            left: cam_rect[0],
            top: cam_rect[1],
            width: cam_rect[2],
            height: cam_rect[3],
            clear_color: wgpu::Color {
                r: 0.09,
                g: 0.11,
                b: 0.15,
                a: 1.0,
            },
        };
        {
            let canvas_view = self.canvas_target.as_ref().expect("canvas_target").view();
            let tr = self.tilemap_renderer.as_mut().expect("tilemap_renderer");
            let _ = tr.sync_and_render(
                gpu,
                canvas_view,
                &mut session.map_editor.map,
                &cam,
                0.0,
                &[],
            );
        }

        // Build vector overlay: world grid + solid rects + Scene2D node diamonds + Gizmo axes
        let mut lines = Vec::new();
        let mut polys = Vec::new();
        let gx0 = cam_rect[0].floor() as i32;
        let gx1 = (cam_rect[0] + cam_rect[2]).ceil() as i32;
        let gy0 = cam_rect[1].floor() as i32;
        let gy1 = (cam_rect[1] + cam_rect[3]).ceil() as i32;
        for gx in gx0..=gx1 {
            let c = [0.35, 0.42, 0.55, 0.25];
            lines.push(Line2d {
                points: vec![[gx as f32, gy0 as f32], [gx as f32, gy1 as f32]],
                width: 0.025,
                color_start: c,
                color_end: c,
                closed: false,
            });
        }
        for gy in gy0..=gy1 {
            let c = [0.35, 0.42, 0.55, 0.25];
            lines.push(Line2d {
                points: vec![[gx0 as f32, gy as f32], [gx1 as f32, gy as f32]],
                width: 0.025,
                color_start: c,
                color_end: c,
                closed: false,
            });
        }
        for r in &session.solid_rects_debug {
            polys.push(Polygon2d {
                points: vec![[r[0], r[1]], [r[2], r[1]], [r[2], r[3]], [r[0], r[3]]],
                fill_color: [0.95, 0.45, 0.20, 0.18],
                outline_color: [1.0, 0.58, 0.25, 0.72],
                outline_width: 0.035,
            });
        }

        let nodes = session.scene_editor.node_world_positions();
        for (_name, pos, selected) in nodes {
            let sz = if selected { 0.22 } else { 0.14 };
            let fill = if selected {
                [1.0, 0.86, 0.25, 0.92]
            } else {
                [0.42, 0.78, 1.0, 0.85]
            };
            polys.push(Polygon2d {
                points: vec![
                    [pos[0], pos[1] - sz],
                    [pos[0] + sz, pos[1]],
                    [pos[0], pos[1] + sz],
                    [pos[0] - sz, pos[1]],
                ],
                fill_color: fill,
                outline_color: [0.08, 0.10, 0.14, 0.95],
                outline_width: 0.03,
            });
            if selected {
                // X axis (red) & Y axis (green) interactive Gizmo handles
                let red = [0.96, 0.28, 0.28, 0.98];
                let green = [0.28, 0.92, 0.42, 0.98];
                lines.push(Line2d {
                    points: vec![pos, [pos[0] + 0.95, pos[1]]],
                    width: 0.06,
                    color_start: red,
                    color_end: red,
                    closed: false,
                });
                lines.push(Line2d {
                    points: vec![pos, [pos[0], pos[1] + 0.95]],
                    width: 0.06,
                    color_start: green,
                    color_end: green,
                    closed: false,
                });
                let tip_r = 0.08;
                polys.push(Polygon2d {
                    points: vec![
                        [pos[0] + 0.95 - tip_r, pos[1] - tip_r],
                        [pos[0] + 0.95 + tip_r, pos[1]],
                        [pos[0] + 0.95 - tip_r, pos[1] + tip_r],
                    ],
                    fill_color: [0.96, 0.28, 0.28, 0.98],
                    outline_color: [0.96, 0.28, 0.28, 0.98],
                    outline_width: 0.0,
                });
            }
        }

        if let Some(vp) = &self.vector_pipeline {
            let canvas_view = self.canvas_target.as_ref().expect("canvas_target").view();
            vp.render(gpu, canvas_view, cam_rect, &lines, &polys, &[]);
        } else {
            let vp = Vector2dPipeline::new(gpu, OffscreenTarget::FORMAT)
                .map_err(|e| format!("Vector2dPipeline: {e}"))?;
            let canvas_view = self.canvas_target.as_ref().expect("canvas_target").view();
            vp.render(gpu, canvas_view, cam_rect, &lines, &polys, &[]);
            self.vector_pipeline = Some(vp);
        }

        // Composite split chrome + canvas onto destination view
        if self.blit_pipeline.is_none() || self.blit_format != Some(dest_format) {
            self.blit_pipeline = Some(StudioSplitBlit::new(gpu, dest_format));
            self.blit_format = Some(dest_format);
        }
        let split_v = (self.chrome_height as f32 / height.max(1) as f32).clamp(0.05, 0.85);
        let chrome_view = self.iced_surface.as_ref().expect("iced_surface").content();
        let canvas_view = self.canvas_target.as_ref().expect("canvas_target").view();
        let _ = w;
        self.blit_pipeline
            .as_ref()
            .expect("blit")
            .render(gpu, dest_view, chrome_view, canvas_view, split_v);
        Ok(())
    }

    pub fn capture_png(
        &mut self,
        gpu: &GpuDevice,
        session: &mut Studio2dSession,
        width: u32,
        height: u32,
    ) -> Result<Vec<u8>, String> {
        let out = OffscreenTarget::new(gpu, width, height)
            .map_err(|e| format!("workbench OffscreenTarget: {e}"))?;
        self.render_to_view(
            gpu,
            session,
            OffscreenTarget::FORMAT,
            out.view(),
            width,
            height,
        )?;
        let (png, _) = capture_png(gpu, &out).map_err(|e| format!("workbench capture_png: {e}"))?;
        Ok(png)
    }
}

struct StudioSplitBlit {
    pipeline: wgpu::RenderPipeline,
    bgl: wgpu::BindGroupLayout,
    sampler: wgpu::Sampler,
}

impl StudioSplitBlit {
    fn new(gpu: &GpuDevice, format: wgpu::TextureFormat) -> Self {
        let shader = gpu.device().create_shader_module(wgpu::ShaderModuleDescriptor {
            label: Some("studio_split_blit"),
            source: wgpu::ShaderSource::Wgsl(Cow::Borrowed(SPLIT_BLIT_WGSL)),
        });
        let bgl = gpu
            .device()
            .create_bind_group_layout(&wgpu::BindGroupLayoutDescriptor {
                label: Some("studio_split_bgl"),
                entries: &[
                    wgpu::BindGroupLayoutEntry {
                        binding: 0,
                        visibility: wgpu::ShaderStages::FRAGMENT,
                        ty: wgpu::BindingType::Texture {
                            sample_type: wgpu::TextureSampleType::Float { filterable: true },
                            view_dimension: wgpu::TextureViewDimension::D2,
                            multisampled: false,
                        },
                        count: None,
                    },
                    wgpu::BindGroupLayoutEntry {
                        binding: 1,
                        visibility: wgpu::ShaderStages::FRAGMENT,
                        ty: wgpu::BindingType::Texture {
                            sample_type: wgpu::TextureSampleType::Float { filterable: true },
                            view_dimension: wgpu::TextureViewDimension::D2,
                            multisampled: false,
                        },
                        count: None,
                    },
                    wgpu::BindGroupLayoutEntry {
                        binding: 2,
                        visibility: wgpu::ShaderStages::FRAGMENT,
                        ty: wgpu::BindingType::Sampler(wgpu::SamplerBindingType::Filtering),
                        count: None,
                    },
                    wgpu::BindGroupLayoutEntry {
                        binding: 3,
                        visibility: wgpu::ShaderStages::FRAGMENT,
                        ty: wgpu::BindingType::Buffer {
                            ty: wgpu::BufferBindingType::Uniform,
                            has_dynamic_offset: false,
                            min_binding_size: None,
                        },
                        count: None,
                    },
                ],
            });
        let layout = gpu
            .device()
            .create_pipeline_layout(&wgpu::PipelineLayoutDescriptor {
                label: Some("studio_split_layout"),
                bind_group_layouts: &[&bgl],
                push_constant_ranges: &[],
            });
        let pipeline = gpu
            .device()
            .create_render_pipeline(&wgpu::RenderPipelineDescriptor {
                label: Some("studio_split_pipe"),
                layout: Some(&layout),
                vertex: wgpu::VertexState {
                    module: &shader,
                    entry_point: Some("vs_main"),
                    buffers: &[],
                    compilation_options: Default::default(),
                },
                fragment: Some(wgpu::FragmentState {
                    module: &shader,
                    entry_point: Some("fs_main"),
                    targets: &[Some(wgpu::ColorTargetState {
                        format,
                        blend: None,
                        write_mask: wgpu::ColorWrites::ALL,
                    })],
                    compilation_options: Default::default(),
                }),
                primitive: wgpu::PrimitiveState::default(),
                depth_stencil: None,
                multisample: wgpu::MultisampleState::default(),
                multiview: None,
                cache: None,
            });
        let sampler = gpu.device().create_sampler(&wgpu::SamplerDescriptor {
            label: Some("studio_split_sampler"),
            mag_filter: wgpu::FilterMode::Linear,
            min_filter: wgpu::FilterMode::Linear,
            ..Default::default()
        });
        Self {
            pipeline,
            bgl,
            sampler,
        }
    }

    fn render(
        &self,
        gpu: &GpuDevice,
        dest_view: &wgpu::TextureView,
        chrome_view: &wgpu::TextureView,
        canvas_view: &wgpu::TextureView,
        split_v: f32,
    ) {
        let ubo = gpu.device().create_buffer(&wgpu::BufferDescriptor {
            label: Some("studio_split_ubo"),
            size: 16,
            usage: wgpu::BufferUsages::UNIFORM | wgpu::BufferUsages::COPY_DST,
            mapped_at_creation: false,
        });
        let mut bytes = [0u8; 16];
        bytes[0..4].copy_from_slice(&split_v.to_le_bytes());
        gpu.queue().write_buffer(&ubo, 0, &bytes);

        let bg = gpu.device().create_bind_group(&wgpu::BindGroupDescriptor {
            label: Some("studio_split_bg"),
            layout: &self.bgl,
            entries: &[
                wgpu::BindGroupEntry {
                    binding: 0,
                    resource: wgpu::BindingResource::TextureView(chrome_view),
                },
                wgpu::BindGroupEntry {
                    binding: 1,
                    resource: wgpu::BindingResource::TextureView(canvas_view),
                },
                wgpu::BindGroupEntry {
                    binding: 2,
                    resource: wgpu::BindingResource::Sampler(&self.sampler),
                },
                wgpu::BindGroupEntry {
                    binding: 3,
                    resource: ubo.as_entire_binding(),
                },
            ],
        });

        let mut enc = gpu
            .device()
            .create_command_encoder(&wgpu::CommandEncoderDescriptor {
                label: Some("studio_split_enc"),
            });
        {
            let mut pass = enc.begin_render_pass(&wgpu::RenderPassDescriptor {
                label: Some("studio_split_pass"),
                color_attachments: &[Some(wgpu::RenderPassColorAttachment {
                    view: dest_view,
                    resolve_target: None,
                    ops: wgpu::Operations {
                        load: wgpu::LoadOp::Clear(wgpu::Color::BLACK),
                        store: wgpu::StoreOp::Store,
                    },
                    depth_slice: None,
                })],
                depth_stencil_attachment: None,
                timestamp_writes: None,
                occlusion_query_set: None,
            });
            pass.set_pipeline(&self.pipeline);
            pass.set_bind_group(0, &bg, &[]);
            pass.draw(0..3, 0..1);
        }
        gpu.queue().submit(Some(enc.finish()));
    }
}

const SPLIT_BLIT_WGSL: &str = r#"
struct Params {
    split_v: f32,
    _pad0: f32,
    _pad1: f32,
    _pad2: f32,
};

@group(0) @binding(0) var tex_chrome: texture_2d<f32>;
@group(0) @binding(1) var tex_canvas: texture_2d<f32>;
@group(0) @binding(2) var samp: sampler;
@group(0) @binding(3) var<uniform> params: Params;

struct VsOut {
    @builtin(position) pos: vec4<f32>,
    @location(0) uv: vec2<f32>,
};

@vertex
fn vs_main(@builtin(vertex_index) vid: u32) -> VsOut {
    var out: VsOut;
    let x = f32((vid & 1u) * 2u) * 2.0 - 1.0;
    let y = f32(((vid >> 1u) & 1u) * 2u) * 2.0 - 1.0;
    out.pos = vec4<f32>(x, y, 0.0, 1.0);
    out.uv = vec2<f32>((x + 1.0) * 0.5, (1.0 - y) * 0.5);
    return out;
}

@fragment
fn fs_main(in: VsOut) -> @location(0) vec4<f32> {
    let s = params.split_v;
    let cy = clamp(in.uv.y / max(s, 0.0001), 0.0, 1.0);
    let vy = clamp((in.uv.y - s) / max(1.0 - s, 0.0001), 0.0, 1.0);
    let c_chrome = textureSampleLevel(tex_chrome, samp, vec2<f32>(in.uv.x, cy), 0.0);
    let c_canvas = textureSampleLevel(tex_canvas, samp, vec2<f32>(in.uv.x, vy), 0.0);
    if (in.uv.y < s) {
        return c_chrome;
    }
    if (abs(in.uv.y - s) < 0.003) {
        return vec4<f32>(0.28, 0.56, 0.88, 1.0);
    }
    return c_canvas;
}
"#;

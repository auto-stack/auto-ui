//! 3/4 oblique top-down 4-pass renderer and sprite animation helper for AGE (`agp`).
//!
//! Renders `Ground -> Overlays (shadows/reticles) -> Y-Sorted Entities -> Atmosphere`
//! on top of [`SpritePipeline`] with crisp `Nearest` sampling and up to 2048x2048 atlases.

use std::collections::HashMap;

use crate::assets::{decode_png_bytes, ImageData};
use crate::renderer::{
    capture::sha256_hex,
    sprite::{frame_uv, SpriteCmd, SpritePipeline, SpriteStore},
    GpuDevice,
};

pub const DEFAULT_OBLIQUE_CAPACITY: usize = 4096;

/// Declarative sprite animation clip sampling a sequence of named frames at `fps`.
#[derive(Debug, Clone, Copy)]
pub struct SpriteAnimClip<'a> {
    pub frames: &'a [&'a str],
    pub fps: f32,
    pub looping: bool,
}

impl<'a> SpriteAnimClip<'a> {
    pub fn frame_index(&self, elapsed: f32) -> usize {
        if self.frames.is_empty() || self.fps <= 0.0 || !elapsed.is_finite() || elapsed <= 0.0 {
            return 0;
        }
        let step = (elapsed * self.fps).floor() as usize;
        if self.looping {
            step % self.frames.len()
        } else {
            step.min(self.frames.len() - 1)
        }
    }

    pub fn frame_at(&self, elapsed: f32) -> &'a str {
        if self.frames.is_empty() {
            return "";
        }
        self.frames[self.frame_index(elapsed)]
    }
}

/// One sprite quad in world coordinates.
#[derive(Debug, Clone)]
pub struct ObliqueSprite {
    pub atlas: String,
    pub rect: [u32; 4],
    pub center: [f32; 2],
    pub size: [f32; 2],
    pub flip: bool,
    pub color: [f32; 4],
}

/// Sprite sorted by `foot_y` ascending in Pass 3.
#[derive(Debug, Clone)]
pub struct YSortedSprite {
    pub foot_y: f32,
    pub sprite: ObliqueSprite,
}

/// Complete 4-pass frame submission for [`Oblique2dRenderer`].
#[derive(Debug, Clone)]
pub struct ObliqueFrame {
    pub clear_color: wgpu::Color,
    pub cam_left: f32,
    pub cam_top: f32,
    pub cam_width: f32,
    pub cam_height: f32,
    pub ground: Vec<ObliqueSprite>,
    pub overlays: Vec<ObliqueSprite>,
    pub y_sorted: Vec<YSortedSprite>,
    pub atmosphere: Vec<ObliqueSprite>,
}

/// Reusable AGE 3/4 oblique 2D renderer owning GPU atlas textures and instanced quad pipeline.
pub struct Oblique2dRenderer {
    pipeline: SpritePipeline,
    store: SpriteStore,
    atlas_sizes: HashMap<String, [u32; 2]>,
}

impl Oblique2dRenderer {
    pub fn new(
        gpu: &GpuDevice,
        format: wgpu::TextureFormat,
        capacity: usize,
    ) -> Result<Self, String> {
        let pipeline = SpritePipeline::new_with_capacity(gpu, format, capacity)
            .map_err(|e| format!("SpritePipeline: {e}"))?;
        Ok(Self {
            pipeline,
            store: SpriteStore::default(),
            atlas_sizes: HashMap::new(),
        })
    }

    pub fn store(&self) -> &SpriteStore {
        &self.store
    }

    pub fn atlas_sizes(&self) -> &HashMap<String, [u32; 2]> {
        &self.atlas_sizes
    }

    /// Decode and upload a static PNG atlas (up to 2048x2048), optionally checking SHA-256.
    pub fn register_png(
        &mut self,
        gpu: &GpuDevice,
        key: &str,
        bytes: &[u8],
        expected_sha256: Option<&str>,
    ) -> Result<[u32; 2], String> {
        let sha = sha256_hex(bytes);
        if let Some(exp) = expected_sha256 {
            if sha != exp {
                return Err(format!("atlas sha256 mismatch for {key}: {sha} != {exp}"));
            }
        }
        let img: ImageData = decode_png_bytes(bytes, &sha)
            .map_err(|e| format!("decode {key}: {e}"))?;
        let dims = [img.width, img.height];
        self.store
            .get_or_upload(gpu, key, &img)
            .map_err(|e| format!("upload {key}: {e}"))?;
        self.atlas_sizes.insert(key.to_string(), dims);
        Ok(dims)
    }

    fn to_cmd(&self, s: &ObliqueSprite) -> Option<SpriteCmd> {
        let [aw, ah] = *self.atlas_sizes.get(&s.atlas)?;
        let uv = frame_uv(s.rect, aw, ah, s.flip).ok()?;
        Some(SpriteCmd {
            center: s.center,
            size: s.size,
            uv,
            color: s.color,
            texture: s.atlas.clone(),
        })
    }

    /// Render a 4-pass [`ObliqueFrame`] onto `view` (clears first, then draws all 4 passes in order).
    pub fn render(
        &self,
        gpu: &GpuDevice,
        view: &wgpu::TextureView,
        frame: &ObliqueFrame,
    ) -> Result<(), String> {
        let mut encoder = gpu
            .device()
            .create_command_encoder(&wgpu::CommandEncoderDescriptor {
                label: Some("agp oblique2d clear"),
            });
        {
            let _pass = encoder.begin_render_pass(&wgpu::RenderPassDescriptor {
                label: Some("agp oblique2d clear pass"),
                color_attachments: &[Some(wgpu::RenderPassColorAttachment {
                    view,
                    depth_slice: None,
                    resolve_target: None,
                    ops: wgpu::Operations {
                        load: wgpu::LoadOp::Clear(frame.clear_color),
                        store: wgpu::StoreOp::Store,
                    },
                })],
                depth_stencil_attachment: None,
                timestamp_writes: None,
                occlusion_query_set: None,
            });
        }
        gpu.queue().submit([encoder.finish()]);

        self.pipeline.set_ortho_camera_with(
            gpu.queue(),
            frame.cam_left,
            frame.cam_left + frame.cam_width,
            frame.cam_top + frame.cam_height,
            frame.cam_top,
        );

        let total = frame.ground.len()
            + frame.overlays.len()
            + frame.y_sorted.len()
            + frame.atmosphere.len();
        let mut cmds: Vec<SpriteCmd> = Vec::with_capacity(total);

        for s in &frame.ground {
            if let Some(c) = self.to_cmd(s) {
                cmds.push(c);
            }
        }
        for s in &frame.overlays {
            if let Some(c) = self.to_cmd(s) {
                cmds.push(c);
            }
        }
        let mut sorted: Vec<&YSortedSprite> = frame.y_sorted.iter().collect();
        sorted.sort_by(|a, b| a.foot_y.total_cmp(&b.foot_y));
        for y in sorted {
            if let Some(c) = self.to_cmd(&y.sprite) {
                cmds.push(c);
            }
        }
        for s in &frame.atmosphere {
            if let Some(c) = self.to_cmd(s) {
                cmds.push(c);
            }
        }

        self.pipeline
            .render_with(gpu.device(), gpu.queue(), view, &cmds, &self.store)
            .map_err(|e| format!("render_with: {e}"))
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::assets::encode_png_rgba;
    use crate::renderer::{capture::capture_png, OffscreenTarget};

    #[test]
    fn sprite_anim_clip_cycles_frames() {
        let clip = SpriteAnimClip {
            frames: &["idle", "step_l", "idle", "step_r"],
            fps: 8.0,
            looping: true,
        };
        assert_eq!(clip.frame_at(0.0), "idle");
        assert_eq!(clip.frame_at(0.13), "step_l");
        assert_eq!(clip.frame_at(0.26), "idle");
        assert_eq!(clip.frame_at(0.38), "step_r");
        assert_eq!(clip.frame_at(0.51), "idle");
    }

    #[test]
    fn ysort_orders_back_to_front() {
        let mk = |foot_y: f32, name: &str| YSortedSprite {
            foot_y,
            sprite: ObliqueSprite {
                atlas: name.into(),
                rect: [0, 0, 1, 1],
                center: [0.0, 0.0],
                size: [1.0, 1.0],
                flip: false,
                color: [1.0; 4],
            },
        };
        let mut items = vec![mk(12.0, "front"), mk(4.0, "back"), mk(8.0, "mid")];
        items.sort_by(|a, b| a.foot_y.total_cmp(&b.foot_y));
        let order: Vec<&str> = items.iter().map(|i| i.sprite.atlas.as_str()).collect();
        assert_eq!(order, vec!["back", "mid", "front"]);
    }

    #[test]
    fn oblique2d_renderer_draws_offscreen_frame() {
        let gpu = GpuDevice::new().expect("GpuDevice");
        let target = OffscreenTarget::new(&gpu, 64, 64).expect("OffscreenTarget");
        let mut renderer =
            Oblique2dRenderer::new(&gpu, OffscreenTarget::FORMAT, 64).expect("Oblique2dRenderer");

        // Build a 2x2 RGBA PNG where pixel (0,0) is red and (1,0) is green
        let rgba = vec![
            255, 0, 0, 255, // (0,0) red
            0, 255, 0, 255, // (1,0) green
            0, 0, 255, 255, // (0,1) blue
            255, 255, 255, 255, // (1,1) white
        ];
        let png_bytes = encode_png_rgba(2, 2, &rgba).expect("encode_png_rgba");
        let dims = renderer
            .register_png(&gpu, "test", &png_bytes, None)
            .expect("register_png");
        assert_eq!(dims, [2, 2]);

        // Put green at foot_y=10 (front) over red at foot_y=5 (back)
        let frame = ObliqueFrame {
            clear_color: wgpu::Color::BLACK,
            cam_left: 0.0,
            cam_top: 0.0,
            cam_width: 4.0,
            cam_height: 4.0,
            ground: vec![],
            overlays: vec![],
            y_sorted: vec![
                YSortedSprite {
                    foot_y: 10.0,
                    sprite: ObliqueSprite {
                        atlas: "test".into(),
                        rect: [1, 0, 1, 1],
                        center: [2.0, 2.0],
                        size: [2.0, 2.0],
                        flip: false,
                        color: [1.0; 4],
                    },
                },
                YSortedSprite {
                    foot_y: 5.0,
                    sprite: ObliqueSprite {
                        atlas: "test".into(),
                        rect: [0, 0, 1, 1],
                        center: [2.0, 2.0],
                        size: [2.0, 2.0],
                        flip: false,
                        color: [1.0; 4],
                    },
                },
            ],
            atmosphere: vec![],
        };
        renderer
            .render(&gpu, target.view(), &frame)
            .expect("render");
        let (_, img) = capture_png(&gpu, &target).expect("capture");
        let px = img.get_pixel(32, 32);
        assert!(px[1] > 200 && px[0] < 30, "expected green in front, got {:?}", px);
    }
}
